//! Save and restore every setting as JSON. Used by the CLI and the GUI.

use crate::device::Keyboard;
use crate::features::firmware::Capabilities;
use crate::features::{advanced as adv, keymap as km, lighting as lt, performance as perf};
use crate::proto::{self, Deadzone, KEYS, Rt};
use anyhow::{Result, bail, ensure};
use std::collections::BTreeSet;

/// Everything madctl can save. Fields added after v1 are optional so older
/// backups still restore.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Backup {
    pub device: String,
    pub he_version: String,
    pub switch_types: Vec<u8>,
    pub actuation: Vec<f32>,
    pub rt: Vec<Rt>,
    pub deadzone: Deadzone,
    pub keymap: Vec<Vec<u16>>,
    #[serde(default)]
    pub competitive_mode: Option<bool>,
    #[serde(default)]
    pub false_touch_prevention: Option<bool>,
    #[serde(default)]
    pub features: Option<adv::KeyboardFeatures>,
    #[serde(default)]
    pub lighting: Option<lt::Lighting>,
    #[serde(default)]
    pub macros: Option<Vec<Vec<km::MacroAction>>>,
    #[serde(default)]
    pub dks: Option<Vec<(u8, adv::Dks)>>,
    #[serde(default)]
    pub tap_dance: Option<Vec<(u8, adv::TapDance)>>,
    #[serde(default)]
    pub key_pairs: Option<Vec<adv::KeyPair>>,
}

/// Read every setting (reads only).
pub fn read_all(kb: &mut Keyboard) -> Result<Backup> {
    let he = proto::he_version(kb)?;
    let keymap = adv::read_keymap(kb)?;
    let layers: Vec<Vec<u16>> = keymap.chunks(KEYS).map(<[u16]>::to_vec).collect();
    let mut dks_slots = BTreeSet::new();
    let mut td_slots = BTreeSet::new();
    for b in adv::find_advanced_bindings(&keymap) {
        match b.target {
            adv::AdvancedRef::Dks(s) => {
                dks_slots.insert(s);
            }
            adv::AdvancedRef::Mt(s) | adv::AdvancedRef::Tgl(s) => {
                td_slots.insert(s);
            }
        }
    }
    let dks = dks_slots.into_iter().map(|s| Ok((s, adv::get_dks(kb, s)?))).collect::<Result<Vec<_>>>()?;
    let tap_dance = td_slots.into_iter().map(|s| Ok((s, adv::get_tap_dance(kb, s)?))).collect::<Result<Vec<_>>>()?;
    let key_pairs = adv::get_key_pairs(kb)?;
    Ok(Backup {
        device: kb.product.clone(),
        he_version: he,
        switch_types: proto::get_switch_types(kb)?,
        actuation: proto::get_actuation_all(kb)?,
        rt: proto::get_rt_all(kb)?,
        deadzone: proto::get_deadzone(kb)?,
        keymap: layers,
        competitive_mode: Some(perf::get_competitive_mode(kb)?.on),
        false_touch_prevention: Some(perf::get_false_touch_prevention(kb)?.on),
        features: Some(adv::get_features(kb)?),
        lighting: Some(lt::get_lighting(kb)?),
        macros: Some(km::get_macros(kb)?.macros),
        dks: Some(dks),
        tap_dance: Some(tap_dance),
        key_pairs: Some(key_pairs),
    })
}

/// Write every setting in `b` back. Returns a line per step for the user.
pub fn write_all(kb: &mut Keyboard, caps: &Capabilities, b: &Backup) -> Result<Vec<String>> {
    caps.require(caps.travel && caps.keymap, "Restore")?;
    if b.switch_types.len() != KEYS || b.actuation.len() != KEYS || b.rt.len() != KEYS {
        bail!("backup does not contain {KEYS}-key data for this keyboard");
    }
    ensure!(b.keymap.len() <= km::LAYERS, "backup has {} keymap layers (max {})", b.keymap.len(), km::LAYERS);
    for (l, layer) in b.keymap.iter().enumerate() {
        ensure!(layer.len() == KEYS, "backup keymap layer {l} has {} entries (expected {KEYS})", layer.len());
        for k in km::LAYOUT {
            let idx = proto::key_index(k.row as usize, k.col as usize);
            km::check_writable(layer[idx])?;
        }
    }
    let mut log = Vec::new();
    let he = proto::he_version(kb)?;
    if b.he_version != he {
        log.push(format!("Note: backup is from firmware {}, keyboard runs {he}", b.he_version));
    }
    let cur = proto::get_switch_types(kb)?;
    let switch_changes: Vec<(u8, u8, u8)> = km::LAYOUT
        .iter()
        .filter_map(|k| {
            let i = proto::key_index(k.row as usize, k.col as usize);
            let t = b.switch_types[i];
            (cur[i] != t).then_some((k.row, k.col, t))
        })
        .collect();
    if !switch_changes.is_empty() {
        caps.require(caps.switch_type, "Switch type")?;
        proto::set_switch_types(kb, &switch_changes)?;
        log.push("Restored switch types (recalibrate afterwards)".into());
    }
    // Enable Competitive mode BEFORE travel writes so 0.01 mm RT values are allowed.
    if caps.mode_switches && b.competitive_mode == Some(true) {
        perf::set_competitive_mode(kb, perf::CompetitiveMode { on: true })?;
    }
    proto::set_actuation_all(kb, &b.actuation)?;
    proto::set_rt_all(kb, &b.rt)?;
    proto::set_deadzone(kb, &b.deadzone)?;
    log.push("Restored actuation, rapid trigger, deadzone".into());
    if caps.mode_switches {
        // Turn Competitive mode OFF AFTER travel writes so RT values are already >= 0.02 mm.
        if b.competitive_mode == Some(false) {
            perf::set_competitive_mode(kb, perf::CompetitiveMode { on: false })?;
        }
        if let Some(on) = b.false_touch_prevention {
            perf::set_false_touch_prevention(kb, perf::FalseTouchPrevention { on })?;
        }
    }
    if let (Some(f), true) = (&b.features, caps.features) {
        adv::set_features(kb, f)?;
        log.push("Restored modes and feature switches".into());
    }
    if let (Some(l), true) = (&b.lighting, caps.lighting && caps.custom_colors) {
        lt::set_lighting(kb, l)?;
        log.push("Restored lighting".into());
    }
    if let (Some(m), true) = (&b.macros, caps.macros) {
        km::set_macros(kb, m)?;
        log.push("Restored macros".into());
    }
    if caps.dks {
        for (slot, d) in b.dks.iter().flatten() {
            adv::set_dks(kb, *slot, d)?;
        }
    }
    if caps.tap_dance {
        for (slot, t) in b.tap_dance.iter().flatten() {
            adv::set_tap_dance(kb, *slot, t)?;
        }
    }
    if let (Some(pairs), true) = (&b.key_pairs, caps.key_pairs) {
        for (slot, p) in pairs.iter().enumerate() {
            adv::set_key_pair(kb, slot as u8, p)?;
        }
    }
    let cur_km = km::get_keymap(kb)?;
    let mut changed = 0;
    for (l, layer) in b.keymap.iter().enumerate() {
        let lay = km::Layer::from_index(l as u8)?;
        for k in km::LAYOUT {
            let i = proto::key_index(k.row as usize, k.col as usize);
            let code = layer[i];
            if cur_km.layers[l][i] != code {
                km::set_key(kb, lay, k.row, k.col, code)?;
                changed += 1;
            }
        }
    }
    log.push(format!("Restored advanced keys and keymap ({changed} keys changed)"));
    Ok(log)
}
