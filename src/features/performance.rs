//! Performance tab and Calibration (MAD60 HE V2, PID 0x1122).
//!
//! Everything here follows the official web driver's `DuckBread` controller
//! with its V2 packet classes (`isV2` is always true for this model) and the
//! `duck-bread-keyboard` config page (`ConfigPage-eQr_MPuY`).
//!
//! What the web app shows under **Performance**:
//! * **Travel** sub-tab: actuation point ("Trigger Travel"), Rapid Trigger on/off,
//!   RT press and release distances, and the "Advanced Settings" button. That
//!   button opens the **deadzone** dialog and nothing else.
//! * **Calibration** sub-tab: start/end calibration and a live view of each key.
//! * **Performance** sub-tab: on/off switches. Two of them belong here:
//!   "False touch prevention mode" (vendor sub 0x1D) and "Competitive mode"
//!   (vendor sub 0x1E). The other four (WASD swap, Mac mode, Win lock,
//!   6-key rollover) are the keyboard "feature" block (sub 0x11) and are not
//!   handled in this file.
//!
//! Distances on the wire are big-endian u16 in 0.01 mm, except where noted.
//!
//! Verification of `proto.rs` against the V2 classes (OneTogThV2, BufferTogTh,
//! OneRTKeyInfoV2, BufferRTKeyInfo, DeadBandV2, MixAxle, Calibration2):
//! all byte offsets, chunk sizes, flash-op sequences and 200 ms sleeps match.
//! Two harmless differences, no corrected copy needed:
//! * The web app asks for a full-size last packet on buffered reads
//!   (e.g. actuation offset 60 size 12, which runs past key 69); `proto::buffer_read`
//!   asks for exactly the keys that are left. The keyboard answers both.
//! * The web app converts mm to raw with `setUint16(mm * 100)`, which truncates
//!   (0.29 mm becomes 28 = 0.28 mm). `proto::mm_to_raw` rounds, which is what
//!   the user meant. Values on the 0.01 mm grid that survive float maths exactly
//!   (like 1.50) come out the same either way.

use crate::device::{Keyboard, Report};
use crate::proto::{self, Deadzone, KEYS, Rt};
use crate::switches;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

/// Vendor-channel sub-command IDs used by this module (`Bu` enum in the web driver).
pub mod sub {
    /// HE protocol / firmware version (`ProtocolVersion`), version at reply bytes 5..7.
    pub const VERSION: u8 = 0x00;
    /// One key's actuation point (`OneTogThV2`).
    pub const ONE_ACTUATION: u8 = 0x03;
    /// One key's rapid trigger (`OneRTKeyInfoV2`).
    pub const ONE_RT: u8 = 0x07;
    /// Old-style "axle calibrate" (`AxleCalibrate`). The V2 page never sends it.
    pub const LEGACY_AXLE_CALIBRATE: u8 = 0x08;
    /// Defined in the web driver's enum but no packet class ever sends it.
    pub const REALTIME_ADC_ONE: u8 = 0x09;
    /// Defined in the web driver's enum but no packet class ever sends it.
    pub const REALTIME_TRIP_ONE: u8 = 0x0A;
    /// Top and bottom deadzone (`DeadBandV2`).
    pub const DEADZONE: u8 = 0x0B;
    /// All actuation points, buffered (`BufferTogTh`).
    pub const BUF_ACTUATION: u8 = 0x0D;
    /// All rapid-trigger entries, buffered (`BufferRTKeyInfo`).
    pub const BUF_RT: u8 = 0x0E;
    /// Switch type per key (`MixAxle`).
    pub const SWITCH_TYPE: u8 = 0x10;
    /// Header of unsolicited "something changed on the keyboard" reports.
    pub const DATA_REPORTING: u8 = 0x14;
    /// Defined in the web driver's enum but no packet class ever sends it.
    pub const REALTIME_ADC_BUFFER: u8 = 0x16;
    /// Defined in the web driver's enum but no packet class ever sends it.
    pub const REALTIME_TRIP_BUFFER: u8 = 0x17;
    /// Start calibration (`Calibration2.start`).
    pub const CAL_START: u8 = 0x18;
    /// Finish and save calibration (`Calibration2.finish`).
    pub const CAL_FINISH: u8 = 0x19;
    /// Live per-key ADC, travel and calibration flag (`adcTripCompStatusBuffer`).
    pub const CAL_LIVE: u8 = 0x1C;
    /// "False touch prevention mode" (`BottomOptimizeSwitch`).
    pub const FALSE_TOUCH: u8 = 0x1D;
    /// "Competitive mode" (`GameModeSwitch`).
    pub const COMPETITIVE: u8 = 0x1E;
    /// Per-key "has been calibrated" flags (`Calibration2.getInitStatusBuffer`).
    pub const CAL_DONE: u8 = 0x1F;
}

// ---------------------------------------------------------------------------
// Limits (web driver tables `sl` / `ul` and the `dl()` lookup)
// ---------------------------------------------------------------------------

/// Switch type the web app uses for all limits on this model (`custom.axosome = 4`,
/// "万磁" / Wanci). The web app does not look at the per-key switch type for limits.
pub const MODEL_SWITCH_TYPE: u8 = 4;
/// Shallowest actuation point, any switch type.
pub const TRAVEL_MIN_MM: f32 = 0.10;
/// Actuation slider step with Competitive mode off.
pub const TRAVEL_STEP_MM: f32 = 0.02;
/// Actuation slider step with Competitive mode on (`travelUpgradeStep`).
pub const TRAVEL_STEP_COMPETITIVE_MM: f32 = 0.01;
/// Smallest RT press/release distance with Competitive mode off (`rtMin`).
pub const RT_MIN_MM: f32 = 0.02;
/// Smallest RT press/release distance with Competitive mode on (`rtUpgradeMin`).
pub const RT_MIN_COMPETITIVE_MM: f32 = 0.01;
/// RT slider step, the same with Competitive mode on or off.
pub const RT_STEP_MM: f32 = 0.01;
/// Deadzone dialog lower bound (`minDeadZone` default).
pub const DEADZONE_MIN_MM: f32 = 0.0;
/// Deadzone dialog upper bound (`maxDeadZone` default; the page passes no override).
pub const DEADZONE_MAX_MM: f32 = 1.0;
/// Deadzone slider step (`interval: 0.02`).
pub const DEADZONE_STEP_MM: f32 = 0.02;
/// How often the web app polls live data while calibrating.
pub const CALIBRATION_POLL_MS: u64 = 150;
/// How long the web app waits after "finish" before re-reading the calibrated flags.
pub const CALIBRATION_FINISH_WAIT_MS: u64 = 500;
/// Lighting brightness cap from the web app's `pl` table. Only the older
/// "MAD 60/68 Lightless/RGB/Ultra/Limit" names get 210 (0xD2); every other
/// model, including this one ("MAD60 HE V2 Ultra"), uses the default 200 (0xC8).
/// This is a Lighting tab value, listed here only because it sits next to the
/// travel tables in the web code.
pub const LED_BRIGHTNESS_MAX: u8 = 0xC8;

/// Allowed ranges and steps for actuation and rapid trigger.
///
/// Built from the web driver's `sl.default` row for one switch type. The
/// firmware-versioned `ul` table only applies to models named "MAD 60 Ultra",
/// "MAD 68 Limit" and similar; this keyboard reports the name
/// "MAD60 HE V2 Ultra", which is not in that table, so the firmware version
/// does not change any limit here.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct TravelLimits {
    /// Switch type the limits were taken from.
    pub switch_type: u8,
    /// Whether Competitive mode was on (changes minimum RT and actuation step).
    pub competitive: bool,
    pub travel_min: f32,
    pub travel_max: f32,
    pub travel_step: f32,
    pub rt_min: f32,
    /// Slider maximum for RT. The web app then clamps to `limit` before writing.
    pub rt_max: f32,
    pub rt_step: f32,
    /// Hard cap applied to every value before it is written (equals `travel_max`).
    pub limit: f32,
}

impl TravelLimits {
    /// Limits for one switch type. Unknown types fall back to the model default (type 4).
    pub fn for_switch(switch_type: u8, competitive: bool) -> Self {
        let st = switches::get(switch_type)
            .or_else(|| switches::get(MODEL_SWITCH_TYPE))
            .expect("switch table contains the model default");
        Self {
            switch_type: st.id,
            competitive,
            travel_min: TRAVEL_MIN_MM,
            travel_max: st.travel_max,
            travel_step: if competitive { TRAVEL_STEP_COMPETITIVE_MM } else { TRAVEL_STEP_MM },
            rt_min: if competitive { RT_MIN_COMPETITIVE_MM } else { RT_MIN_MM },
            rt_max: st.rt_max,
            rt_step: RT_STEP_MM,
            limit: st.travel_max,
        }
    }

    /// The limits the web app actually uses for this keyboard (type 4: 0.10-3.50 mm).
    pub fn web_default(competitive: bool) -> Self {
        Self::for_switch(MODEL_SWITCH_TYPE, competitive)
    }

    /// Largest RT value that will be written (`min(rt_max, limit)`).
    pub fn rt_cap(&self) -> f32 {
        self.rt_max.min(self.limit)
    }

    /// Check one actuation point.
    pub fn check_actuation(&self, mm: f32) -> Result<()> {
        check_range("actuation", mm, self.travel_min, self.limit)?;
        check_step("actuation", mm, self.travel_step)
    }

    /// Check one RT press or release distance.
    pub fn check_rt(&self, what: &str, mm: f32) -> Result<()> {
        check_range(what, mm, self.rt_min, self.rt_cap())?;
        check_step(what, mm, self.rt_step)
    }
}

/// Round `mm` to the nearest multiple of `step` (both in mm, 0.01 mm resolution).
pub fn snap_to_step(mm: f32, step: f32) -> f32 {
    let s = proto::mm_to_raw(step).max(1) as f32;
    ((mm * 100.0 / s).round() * s) / 100.0
}

fn check_range(what: &str, mm: f32, min: f32, max: f32) -> Result<()> {
    // compare in 0.01 mm units so 3.5 == 3.50 regardless of float noise
    let (v, lo, hi) = (proto::mm_to_raw(mm.max(0.0)), proto::mm_to_raw(min), proto::mm_to_raw(max));
    if !mm.is_finite() || mm < 0.0 || v < lo || v > hi {
        bail!("{what} {mm:.2} mm is outside {min:.2}-{max:.2} mm");
    }
    Ok(())
}

fn check_step(what: &str, mm: f32, step: f32) -> Result<()> {
    let s = proto::mm_to_raw(step).max(1);
    let v = proto::mm_to_raw(mm);
    if (mm * 100.0 - v as f32).abs() > 0.05 || !v.is_multiple_of(s) {
        bail!(
            "{what} {mm} mm is not on the {step:.2} mm step (nearest: {:.2} mm)",
            snap_to_step(mm, step)
        );
    }
    Ok(())
}

/// Limits for the keyboard as it is now (reads Competitive mode).
pub fn get_limits(kb: &mut Keyboard) -> Result<TravelLimits> {
    Ok(TravelLimits::web_default(get_competitive_mode(kb)?.on))
}

// ---------------------------------------------------------------------------
// Actuation point ("Trigger Travel")
// ---------------------------------------------------------------------------

/// Actuation point of all 70 matrix positions in mm, row-major (row * 14 + col).
///
/// The key registers as pressed once it goes this deep, and releases when it
/// comes back above it (unless rapid trigger is on).
/// Range 0.10-3.50 mm; step 0.02 mm, or 0.01 mm with Competitive mode on.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Actuation(pub Vec<f32>);

/// Read all actuation points (buffered sub 0x0D, 12 keys per reply).
pub fn get_actuation(kb: &mut Keyboard) -> Result<Actuation> {
    Ok(Actuation(proto::get_actuation_all(kb)?))
}

/// Write all actuation points the way the web app does (buffered sub 0x0D,
/// 11 keys per packet, erase on the first packet, commit on the last, 200 ms
/// pauses). Only entries that differ from what the keyboard holds now are
/// range-checked, so empty matrix positions pass through untouched.
pub fn set_actuation(kb: &mut Keyboard, new: &Actuation) -> Result<()> {
    let lim = get_limits(kb)?;
    set_actuation_with(kb, new, &lim)
}

fn set_actuation_with(kb: &mut Keyboard, new: &Actuation, lim: &TravelLimits) -> Result<()> {
    if new.0.len() != KEYS {
        bail!("expected {KEYS} actuation values, got {}", new.0.len());
    }
    let cur = proto::get_actuation_all(kb)?;
    for (i, (&n, &c)) in new.0.iter().zip(&cur).enumerate() {
        if proto::mm_to_raw(n) != proto::mm_to_raw(c) {
            lim.check_actuation(n)
                .map_err(|e| e.context(format!("key {},{}", i / proto::COLS, i % proto::COLS)))?;
        }
    }
    proto::set_actuation_all(kb, &new.0)
}

// ---------------------------------------------------------------------------
// Rapid trigger ("Fast trigger mode (RT)")
// ---------------------------------------------------------------------------

/// Rapid trigger for all 70 matrix positions, row-major.
///
/// Each entry: `on`, `press` (how far a released key must go back down to
/// fire again; the web app calls it "Rapid trigger travel") and `release`
/// (how far a pressed key must come up to let go; the web app calls it
/// "Quickly reset your travel"). Range 0.02-3.50 mm (0.01 mm minimum with
/// Competitive mode on), step 0.01 mm.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RapidTrigger(pub Vec<Rt>);

/// Read all RT entries (buffered sub 0x0E, 4 keys x 5 bytes per reply).
pub fn get_rapid_trigger(kb: &mut Keyboard) -> Result<RapidTrigger> {
    Ok(RapidTrigger(proto::get_rt_all(kb)?))
}

/// Write all RT entries (buffered sub 0x0E, 4 keys per packet, erase/commit,
/// 200 ms pauses). Changed entries are range-checked; the web app writes
/// press/release even when RT is off, so both are checked either way.
pub fn set_rapid_trigger(kb: &mut Keyboard, new: &RapidTrigger) -> Result<()> {
    let lim = get_limits(kb)?;
    set_rapid_trigger_with(kb, new, &lim)
}

fn set_rapid_trigger_with(kb: &mut Keyboard, new: &RapidTrigger, lim: &TravelLimits) -> Result<()> {
    if new.0.len() != KEYS {
        bail!("expected {KEYS} rapid-trigger entries, got {}", new.0.len());
    }
    let cur = proto::get_rt_all(kb)?;
    for (i, (n, c)) in new.0.iter().zip(&cur).enumerate() {
        if n != c {
            let at = format!("key {},{}", i / proto::COLS, i % proto::COLS);
            lim.check_rt("RT press", n.press).map_err(|e| e.context(at.clone()))?;
            lim.check_rt("RT release", n.release).map_err(|e| e.context(at))?;
        }
    }
    proto::set_rt_all(kb, &new.0)
}

// ---------------------------------------------------------------------------
// Deadzone (the "Advanced Settings" button in the RT panel)
// ---------------------------------------------------------------------------

/// Read the deadzone (sub 0x0B; reply: top u16 @3, bottom u16 @5, 0.01 mm).
///
/// `top` is the web app's "Press (trigger)" slider: travel right under the
/// keycap's rest position that is ignored. `bottom` is "Lift (reset)": travel
/// just above bottom-out that is ignored. Both 0.00-1.00 mm, step 0.02 mm.
pub fn get_deadzone(kb: &mut Keyboard) -> Result<Deadzone> {
    proto::get_deadzone(kb)
}

/// Check a deadzone against the dialog's limits (0.00-1.00 mm, 0.02 mm step).
pub fn check_deadzone(dz: &Deadzone) -> Result<()> {
    for (what, v) in [("top deadzone", dz.top), ("bottom deadzone", dz.bottom)] {
        check_range(what, v, DEADZONE_MIN_MM, DEADZONE_MAX_MM)?;
        check_step(what, v, DEADZONE_STEP_MM)?;
    }
    Ok(())
}

/// Write the deadzone (sub 0x0B: `03 96 0B top_hi top_lo bot_hi bot_lo`).
pub fn set_deadzone(kb: &mut Keyboard, dz: &Deadzone) -> Result<()> {
    check_deadzone(dz)?;
    proto::set_deadzone(kb, dz)
}

// ---------------------------------------------------------------------------
// False touch prevention (sub 0x1D, BottomOptimizeSwitch)
// ---------------------------------------------------------------------------

/// "False touch prevention mode": the firmware smooths readings near the
/// bottom of the press so desk vibration or up to ~0.1 mm of switch
/// wobble/tolerance does not cause a stray press or release.
/// One byte on the wire: 0 = off, 1 = on. No firmware gate on this model.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FalseTouchPrevention {
    pub on: bool,
}

/// Read: `02 96 1D` -> reply byte 3 = 0/1. The web app sends this on load.
pub fn get_false_touch_prevention(kb: &mut Keyboard) -> Result<FalseTouchPrevention> {
    let r = proto::custom(kb, true, sub::FALSE_TOUCH, &[])?;
    Ok(FalseTouchPrevention { on: r[3] != 0 })
}

/// Write: `03 96 1D 00|01`. Takes effect at once; no save step.
pub fn set_false_touch_prevention(kb: &mut Keyboard, v: FalseTouchPrevention) -> Result<()> {
    proto::custom(kb, false, sub::FALSE_TOUCH, &[v.on as u8])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Competitive mode (sub 0x1E, GameModeSwitch V2)
// ---------------------------------------------------------------------------

/// "Competitive mode": switches the firmware to its high-performance path.
/// The web app then lowers the minimum RT distance from 0.02 to 0.01 mm and
/// the actuation step from 0.02 to 0.01 mm. One byte: 0 = off, 1 = on.
///
/// Gate in the web app: the switch is only shown when the device title is not
/// "MAD60 HE", "MAD68 HE" or "MAD 60 HE". This keyboard's title is
/// "MAD60 HE V2", so it is shown. The controller reads it only when `isV2`
/// (always true here). There is no firmware-version check on this model.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompetitiveMode {
    pub on: bool,
}

/// Read: `02 96 1E` -> reply byte 3 = 0/1. The web app sends this on load.
pub fn get_competitive_mode(kb: &mut Keyboard) -> Result<CompetitiveMode> {
    let r = proto::custom(kb, true, sub::COMPETITIVE, &[])?;
    Ok(CompetitiveMode { on: r[3] != 0 })
}

/// Write: `03 96 1E 00|01`. Takes effect at once; no save step.
///
/// Turning it off does not change stored RT values. If any key has RT at
/// 0.01 mm it stays there; this function refuses to turn the mode off in
/// that case so the keyboard never holds a value the normal limits reject.
pub fn set_competitive_mode(kb: &mut Keyboard, v: CompetitiveMode) -> Result<()> {
    if !v.on {
        let rt = proto::get_rt_all(kb)?;
        if let Some((i, _)) = rt.iter().enumerate().find(|(i, r)| {
            crate::features::keymap::physical_key((i / proto::COLS) as u8, (i % proto::COLS) as u8).is_some()
                && (proto::mm_to_raw(r.press) < proto::mm_to_raw(RT_MIN_MM)
                    || proto::mm_to_raw(r.release) < proto::mm_to_raw(RT_MIN_MM))
        }) {
            bail!(
                "key {},{} uses rapid trigger below {RT_MIN_MM:.2} mm; raise it before turning Competitive mode off",
                i / proto::COLS,
                i % proto::COLS
            );
        }
    }
    proto::custom(kb, false, sub::COMPETITIVE, &[v.on as u8])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Calibration
// ---------------------------------------------------------------------------

/// One key's live reading during calibration (sub 0x1C, 5 bytes per key).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct CalibrationKey {
    /// Raw hall-sensor reading (u16).
    pub adc: u16,
    /// Current depth in mm as the firmware computes it.
    pub travel_mm: f32,
    /// Firmware says this key has finished calibrating (web app turns it green).
    pub done: bool,
}

/// Which keys hold a calibration (sub 0x1F, one byte per key, 24 keys per reply).
/// `true` = the key has been calibrated.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CalibrationStatus(pub Vec<bool>);

/// Live ADC, depth and "done" flag for all keys (sub 0x1C, 4 keys per reply).
/// The web app sends this when you open the Calibration tab and every 150 ms
/// while calibration runs. It has no side effect.
pub fn get_calibration_live(kb: &mut Keyboard) -> Result<Vec<CalibrationKey>> {
    Ok(proto::live(kb)?
        .into_iter()
        .map(|k| CalibrationKey { adc: k.adc, travel_mm: k.depth, done: k.status != 0 })
        .collect())
}

/// Which keys are calibrated (sub 0x1F). Read on opening the Calibration tab
/// and 500 ms after finishing. No side effect.
pub fn get_calibration_status(kb: &mut Keyboard) -> Result<CalibrationStatus> {
    Ok(CalibrationStatus(proto::calibration_status(kb)?.into_iter().map(|b| b != 0).collect()))
}

/// Start calibration: `03 96 18`. From now on the firmware records each key's
/// top and bottom. Press every key slowly to the bottom, hold about 1 s,
/// 2-3 times, then call [`calibration_finish`].
pub fn calibration_start(kb: &mut Keyboard) -> Result<()> {
    proto::calibration_start(kb)
}

/// Finish and save: `03 96 19`, then wait 500 ms like the web app.
/// Read [`get_calibration_status`] afterwards to see which keys took.
pub fn calibration_finish(kb: &mut Keyboard) -> Result<()> {
    proto::calibration_finish(kb)
}

// ---------------------------------------------------------------------------
// Unsolicited reports
// ---------------------------------------------------------------------------

/// Unsolicited report the keyboard pushes when a setting is changed with an
/// Fn shortcut on the keyboard itself: `02 96 14 <type>`. The web app then
/// re-reads the feature block (0x11) and/or the default layer (0x13).
/// Nothing performance-related is reported this way on this model.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DataReport {
    /// type 1: default layer changed (re-read layer and features)
    DefaultLayer,
    /// type 2: WASD/arrow swap toggled
    SwapWasd,
    /// type 3: Mac/Windows mode toggled
    MacMode,
    /// type 4: Windows-key lock toggled
    WinLock,
    /// type 5: N-key / 6-key rollover toggled
    NKro,
    /// anything else (0 = none)
    Other(u8),
}

/// Recognise a `02 96 14 <type>` report. Returns `None` for any other report.
pub fn parse_data_report(r: &Report) -> Option<DataReport> {
    if r[0] != proto::VIA_GET || r[1] != proto::CUSTOM_ID || r[2] != sub::DATA_REPORTING {
        return None;
    }
    Some(match r[3] {
        1 => DataReport::DefaultLayer,
        2 => DataReport::SwapWasd,
        3 => DataReport::MacMode,
        4 => DataReport::WinLock,
        5 => DataReport::NKro,
        t => DataReport::Other(t),
    })
}

// ---------------------------------------------------------------------------
// Everything at once (backup / restore)
// ---------------------------------------------------------------------------

/// All Performance-tab settings, as the web app stores them in a profile.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PerformanceSettings {
    pub actuation: Actuation,
    pub rapid_trigger: RapidTrigger,
    pub deadzone: Deadzone,
    pub false_touch_prevention: FalseTouchPrevention,
    pub competitive_mode: CompetitiveMode,
}

/// Read everything with the same pure reads the web app sends on load.
pub fn get_performance(kb: &mut Keyboard) -> Result<PerformanceSettings> {
    Ok(PerformanceSettings {
        actuation: get_actuation(kb)?,
        rapid_trigger: get_rapid_trigger(kb)?,
        deadzone: get_deadzone(kb)?,
        false_touch_prevention: get_false_touch_prevention(kb)?,
        competitive_mode: get_competitive_mode(kb)?,
    })
}

/// Write everything in the web app's profile-apply order: deadzone,
/// actuation, rapid trigger, false touch prevention, competitive mode.
/// Values are checked against the limits of the *target* competitive mode.
/// If the target turns Competitive mode on, it is switched on first so the
/// keyboard never holds 0.01 mm values with the mode off.
pub fn set_performance(kb: &mut Keyboard, s: &PerformanceSettings) -> Result<()> {
    let lim = TravelLimits::web_default(s.competitive_mode.on);
    check_deadzone(&s.deadzone)?;
    if s.competitive_mode.on {
        proto::custom(kb, false, sub::COMPETITIVE, &[1])?;
    }
    set_deadzone(kb, &s.deadzone)?;
    set_actuation_with(kb, &s.actuation, &lim)?;
    set_rapid_trigger_with(kb, &s.rapid_trigger, &lim)?;
    set_false_touch_prevention(kb, s.false_touch_prevention)?;
    set_competitive_mode(kb, s.competitive_mode)
}

/// Requests the web app itself sends when it loads this keyboard and that
/// change nothing (first packet shown for buffered reads; the rest only move
/// the offset). Bytes after these are zero.
pub const SAFE_READS: &[(&str, &[u8])] = &[
    ("HE protocol version", &[0x02, 0x96, 0x00]),
    ("actuation, keys 0-11", &[0x02, 0x96, 0x0D, 0x00, 0x00, 0x00, 0x00, 0x0C]),
    ("rapid trigger, keys 0-3", &[0x02, 0x96, 0x0E, 0x00, 0x00, 0x00, 0x00, 0x04]),
    ("switch types, keys 0-22", &[0x02, 0x96, 0x10, 0x00, 0x00, 0x04, 0x00, 0x00, 0x17]),
    ("deadzone", &[0x02, 0x96, 0x0B]),
    ("false touch prevention", &[0x02, 0x96, 0x1D]),
    ("competitive mode", &[0x02, 0x96, 0x1E]),
];

/// Requests that look like reads (command 0x02) but start something.
/// Never send these as "reads".
pub const NOT_SAFE_GETS: &[(&str, &[u8])] = &[
    // MixAxle sub-field START_CFG = 1: opens a switch-type config session.
    ("switch-type config start", &[0x02, 0x96, 0x10, 0x00, 0x00, 0x01]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_limits_for_this_model() {
        let off = TravelLimits::web_default(false);
        assert_eq!((off.travel_min, off.travel_max, off.limit), (0.10, 3.5, 3.5));
        assert!(off.check_actuation(1.5).is_ok());
        assert!(off.check_actuation(1.51).is_err());
        assert!(off.check_rt("p", 0.01).is_err());
        assert!(off.check_rt("p", 3.51).is_err()); // clamped to limit 3.50
        let on = TravelLimits::web_default(true);
        assert!(on.check_actuation(1.51).is_ok());
        assert!(on.check_rt("p", 0.01).is_ok());
    }

    #[test]
    fn deadzone_grid() {
        assert!(check_deadzone(&Deadzone { top: 0.1, bottom: 0.1 }).is_ok());
        assert!(check_deadzone(&Deadzone { top: 0.11, bottom: 0.1 }).is_err());
        assert!(check_deadzone(&Deadzone { top: 1.02, bottom: 0.1 }).is_err());
    }

    #[test]
    fn data_report() {
        let mut r = [0u8; 32];
        r[..4].copy_from_slice(&[0x02, 0x96, 0x14, 0x03]);
        assert_eq!(parse_data_report(&r), Some(DataReport::MacMode));
        r[2] = 0x13;
        assert_eq!(parse_data_report(&r), None);
    }
}
