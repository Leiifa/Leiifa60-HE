//! Switch-type table used by the firmware's per-key "switch type" setting.
//!
//! Values and limits are the ones the official web driver ships for this
//! keyboard family. The firmware converts sensor readings to millimetres based
//! on the switch type, so the type must match the switches actually installed.

use anyhow::{Result, bail};

#[derive(Debug)]
pub struct SwitchType {
    pub id: u8,
    pub name: &'static str,
    pub travel_max: f32,
    pub rt_max: f32,
}

pub const TRAVEL_MIN: f32 = 0.10;
pub const RT_MIN: f32 = 0.01;

/// Switch types 10 and 11 are accepted by HE 1.01's `SET 0x96 0x10` command,
/// but `switch_vtable_init` (`0x08015E0C`) only populates slots 0..=9 and
/// leaves 10 and 11 as NULL pointers — making any key assigned type 10 or 11
/// return 0.00 mm permanently (dead key). Keep them in `TYPES` so existing
/// hardware readings still decode cleanly, but refuse to write them.
pub const BROKEN_ON_HE_1_01: &[u8] = &[10, 11];

pub const TYPES: &[SwitchType] = &[
    SwitchType { id: 3, name: "磁玉 (Ciyu)", travel_max: 3.4, rt_max: 3.41 },
    SwitchType { id: 4, name: "万磁 (Wanci) — factory default on MAD60 HE V2", travel_max: 3.5, rt_max: 3.51 },
    SwitchType { id: 5, name: "禾金磁珀 (Hejin Magnetic Amber)", travel_max: 4.0, rt_max: 4.01 },
    SwitchType { id: 6, name: "禾金磁珀PRO (Hejin Magnetic Amber Pro)", travel_max: 3.5, rt_max: 3.51 },
    SwitchType { id: 7, name: "TTC 天王电竞 (TTC eSports)", travel_max: 3.4, rt_max: 3.41 },
    SwitchType { id: 8, name: "HUANO 欧米茄 (Huano Omega)", travel_max: 3.5, rt_max: 3.51 },
    SwitchType { id: 9, name: "凯华磁神 (Kailh magnetic)", travel_max: 3.4, rt_max: 3.41 },
    SwitchType { id: 10, name: "禾金矮轴 (Hejin low-profile)", travel_max: 3.3, rt_max: 3.31 },
    SwitchType { id: 11, name: "佳达隆矮轴 (Gateron low-profile)", travel_max: 3.3, rt_max: 3.31 },
];

pub fn get(id: u8) -> Option<&'static SwitchType> {
    TYPES.iter().find(|t| t.id == id)
}

/// True when `id` is a known switch type that is safe to write on stock HE 1.01
/// firmware (types 3..=9). Types 10 and 11 are blocked because HE 1.01 leaves
/// their travel-curve pointers NULL, causing keys to stop responding.
pub fn is_safe_to_write(id: u8) -> bool {
    get(id).is_some() && !BROKEN_ON_HE_1_01.contains(&id)
}

/// Validate that `id` is a known switch type safe to write to HE 1.01.
pub fn check_writable(id: u8) -> Result<&'static SwitchType> {
    if BROKEN_ON_HE_1_01.contains(&id) {
        bail!(
            "switch type {id} ({}) is blocked on HE 1.01: a stock firmware bug leaves its travel curve missing, making the key read 0.00 mm permanently (dead key). Pick type 3–9 instead",
            plain_name(id)
        );
    }
    get(id).ok_or_else(|| anyhow::anyhow!("unknown switch type {id}"))
}

/// Switch types safe to offer in UI pickers (excludes broken HE 1.01 types 10 & 11).
pub fn writable_types() -> impl Iterator<Item = &'static SwitchType> {
    TYPES.iter().filter(|t| is_safe_to_write(t.id))
}

/// Plain English name for a switch type (the table above keeps the web
/// driver's original names).
pub fn plain_name(id: u8) -> &'static str {
    match id {
        3 => "Magnetic Jade",
        4 => "Factory switch",
        5 => "Hejin Magnetic Amber",
        6 => "Hejin Magnetic Amber Pro",
        7 => "TTC eSports",
        8 => "Huano Omega",
        9 => "Kailh Magnetic",
        10 => "Hejin low-profile",
        11 => "Gateron low-profile",
        _ => "Unknown switch",
    }
}

/// A switch you can pick by name on the Switch Selector page, and the
/// firmware type it maps to. The firmware has no entry for most switches
/// sold today, so each one maps to the type with the same travel.
pub struct SwitchModel {
    pub name: &'static str,
    /// Second line on the tile ("3.4 mm, type 3").
    pub note: &'static str,
    pub switch_type: u8,
}

pub const MODELS: &[SwitchModel] = &[
    SwitchModel { name: "Factory 3.5 mm", note: "The switch the MAD60 HE V2 ships with", switch_type: 4 },
    // 3.4 mm; type 3 checked by feel on L and ' (2026-12-01): 1.70 mm fires at about half press
    SwitchModel { name: "Geonworks Raptor HE V2", note: "3.4 mm travel", switch_type: 3 },
    // checked on Z X C V B (2026-12-01): full press reads 4.00 mm after calibration
    SwitchModel { name: "4 mm", note: "Any magnetic switch with 4.0 mm travel", switch_type: 5 },
];

/// Sensor swing (raw reading at rest minus raw reading at the bottom) above
/// which a key on a 3.5 mm-or-shorter type gets the "check it" hint.
///
/// Measured 2026-12-01 (`backups/measure-all-keys-2026-12-01.txt` and the
/// journal): the whole board swung 1096-1397 (median 1234), the five 4 mm
/// switches 1327-1399, the two Raptor HE V2 switches 1259 and 1356. The
/// ranges overlap, so this only ever flags a key to look at; it never picks a type.
pub const LONG_SWING_HINT: u16 = 1330;

/// True when a key's swing looks like a longer switch than its type says.
pub fn reads_longer(switch_type: u8, swing: u16) -> bool {
    get(switch_type).is_some_and(|t| t.travel_max <= 3.5) && swing > LONG_SWING_HINT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_map_to_known_types() {
        for m in MODELS {
            assert!(get(m.switch_type).is_some(), "{}", m.name);
        }
        let ty = |n: &str| MODELS.iter().find(|m| m.name == n).unwrap().switch_type;
        assert_eq!(ty("Geonworks Raptor HE V2"), 3);
        assert_eq!(ty("4 mm"), 5);
        assert_eq!(ty("Factory 3.5 mm"), 4);
    }

    #[test]
    fn swing_hint_only_flags_short_types() {
        assert!(reads_longer(4, 1349)); // a 4 mm switch still set to the factory type
        assert!(!reads_longer(4, 1234)); // typical factory switch
        assert!(!reads_longer(5, 1399)); // already set to 4 mm
        assert!(!reads_longer(99, 1500)); // unknown type: no hint
    }

    #[test]
    fn broken_he_1_01_types_10_and_11_are_blocked_for_writes() {
        for id in 3..=9 {
            assert!(is_safe_to_write(id), "type {id} should be writable");
            assert!(check_writable(id).is_ok(), "type {id} should pass check_writable");
        }
        for id in [10u8, 11] {
            // Still readable/known so existing hardware values decode cleanly
            assert!(get(id).is_some(), "type {id} should still decode on read");
            assert!(!is_safe_to_write(id), "type {id} must not be writable");
            let err = check_writable(id).unwrap_err().to_string();
            assert!(err.contains("dead key"), "unexpected error: {err}");
        }
        assert!(check_writable(0).is_err());
        assert!(check_writable(42).is_err());
        let ids: Vec<u8> = writable_types().map(|t| t.id).collect();
        assert_eq!(ids, vec![3, 4, 5, 6, 7, 8, 9]);
    }
}
