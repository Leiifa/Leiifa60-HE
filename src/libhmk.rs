//! Typed Raw HID client for custom `libhmk` firmware (`373B:1123`, `0xFFAB/0x00AB`)
//! covering 4 Profiles, 4-Layer Keymap, Actuation/Rapid Trigger/Continuous RT,
//! 32-Slot Advanced Keys (SOCD, Rappy Snappy, DKS, Tap-Hold, Toggle, Macro),
//! 128-Node Macros, Analog Gamepad (XInput), and our MAD60 HE V2 Stage 4
//! Layered RGB Engine + Real Tachyon Mode (`0xE0..0xE7`).

use crate::iap::{LIBHMK_PID, LIBHMK_USAGE, LIBHMK_USAGE_PAGE, NORMAL_VID};
use anyhow::{Context, Result, anyhow, bail, ensure};
use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};

pub const NUM_PROFILES: usize = 4;
pub const NUM_LAYERS: usize = 4;
pub const NUM_KEYS: usize = 61;
pub const NUM_ADVANCED_KEYS: usize = 32;
pub const NUM_MACRO_NODES: usize = 128;
pub const ADV_KEY_WIRE_LEN: usize = 12;
pub const MACRO_NODE_WIRE_LEN: usize = 4;
pub const MACRO_NODE_NONE: u8 = 0xFF;

pub const RGB_LED_COUNT: usize = 61;
pub const RGB_MAX_LAYERS: usize = 4;
pub const RGB_SOFT_CAP: u8 = 178; // ~70%

pub const CMD_FIRMWARE_VERSION: u8 = 0x00;
pub const CMD_REBOOT: u8 = 0x01;
pub const CMD_BOOTLOADER: u8 = 0x02;
pub const CMD_RECALIBRATE: u8 = 0x04;
pub const CMD_ANALOG_INFO: u8 = 0x05;
pub const CMD_GET_PROFILE: u8 = 0x08;
pub const CMD_GET_OPTIONS: u8 = 0x09;
pub const CMD_SET_OPTIONS: u8 = 0x0A;
pub const CMD_RESET_PROFILE: u8 = 0x0B;
pub const CMD_DUPLICATE_PROFILE: u8 = 0x0C;
pub const CMD_SAVE_CALIBRATION_THRESHOLD: u8 = 0x0F;
pub const CMD_UNKNOWN: u8 = 0xFF;

pub const CMD_GET_KEYMAP: u8 = 0x80;
pub const CMD_SET_KEYMAP: u8 = 0x81;
pub const CMD_GET_ACTUATION_MAP: u8 = 0x82;
pub const CMD_SET_ACTUATION_MAP: u8 = 0x83;
pub const CMD_GET_ADVANCED_KEYS: u8 = 0x84;
pub const CMD_SET_ADVANCED_KEYS: u8 = 0x85;
pub const CMD_GET_GAMEPAD_BUTTONS: u8 = 0x88;
pub const CMD_SET_GAMEPAD_BUTTONS: u8 = 0x89;
pub const CMD_GET_GAMEPAD_OPTIONS: u8 = 0x8A;
pub const CMD_SET_GAMEPAD_OPTIONS: u8 = 0x8B;
pub const CMD_GET_MACROS: u8 = 0x8C;
pub const CMD_SET_MACROS: u8 = 0x8D;

pub const CMD_RGB_GET_STATE: u8 = 0xE0;
pub const CMD_RGB_SET_STATE: u8 = 0xE1;
pub const CMD_RGB_GET_LAYER: u8 = 0xE2;
pub const CMD_RGB_SET_LAYER: u8 = 0xE3;
pub const CMD_RGB_GET_PER_KEY: u8 = 0xE4;
pub const CMD_RGB_SET_PER_KEY: u8 = 0xE5;
pub const CMD_RGB_APPLY_PRESET: u8 = 0xE6;
pub const CMD_SET_PROFILE: u8 = 0xE7;
pub const CMD_RESET_KEY_CALIBRATION: u8 = 0xE8;
pub const CMD_GET_KEY_CALIBRATION: u8 = 0xE9;
pub const CMD_RGB_GET_INDICATORS: u8 = 0xEA;
pub const CMD_RGB_SET_INDICATORS: u8 = 0xEB;
pub const CMD_GET_SWITCH_TYPES: u8 = 0xEC;
pub const CMD_SET_SWITCH_TYPES: u8 = 0xED;
pub const CMD_GET_HEALTH: u8 = 0xEE;
pub const CMD_GET_PERF_CONFIG: u8 = 0xEF;
pub const CMD_SET_PERF_CONFIG: u8 = 0xF0;
pub const CMD_GET_ACTUATION_HD: u8 = 0xF1;
pub const CMD_SET_ACTUATION_HD: u8 = 0xF2;
pub const CMD_ANALOG_INFO_HD: u8 = 0xF3;

pub const ACT2_UNIT_UM: u16 = 5;
pub const ACT2_UNIT_MM: f32 = 0.005;
pub const ACT2_MAX_UNITS: u16 = 800; // 4.000 mm
pub const ACT2_MIN_ACT_UNITS: u16 = 2; // 0.010 mm
pub const ACT2_KEYS_PER_PACKET: usize = 15;
pub const ANALOG_HD_KEYS_PER_PACKET: usize = 15;

pub const PERF_FLAG_ANTI_TOUCH: u8 = 1 << 0;
pub const PERF_FLAG_HYPER_TACHYON: u8 = 1 << 1;
pub const PERF_FLAG_TOURNAMENT_SAFE: u8 = 1 << 2;
pub const PERF_FLAGS_MASK: u8 =
    PERF_FLAG_ANTI_TOUCH | PERF_FLAG_HYPER_TACHYON | PERF_FLAG_TOURNAMENT_SAFE;
pub const PERF_MAX_PRIORITY_KEYS: usize = 8;
pub const PERF_MAX_PRIORITY_MUXES: usize = 4;
pub const PERF_CONFIG_WIRE_LEN: usize = 16;
pub const PERF_KEY_MASK_VALID: u64 = (1u64 << NUM_KEYS) - 1;

pub const HEALTH_EXT_WIRE_LEN: usize = 24;
pub const HEALTH_FEAT_ACT2_HD: u32 = 1 << 0;
pub const HEALTH_FEAT_SOF_PHASE_LOCK: u32 = 1 << 1;
pub const HEALTH_FEAT_PVM_2V9_GUARD: u32 = 1 << 2;
pub const HEALTH_FEAT_TOURNAMENT_SAFE_AVAIL: u32 = 1 << 3;
pub const HEALTH_FEAT_MUX_BLEED_SHIELD: u32 = 1 << 4;
pub const HEALTH_FEAT_WL_DEBOUNCE: u32 = 1 << 5;
pub const HEALTH_FEAT_WL_RAM_FALLBACK: u32 = 1 << 6;
pub const HEALTH_FEAT_MAGNETIC_ANOMALY: u32 = 1 << 7;
pub const HEALTH_FEAT_SOF_LOCKED_NOW: u32 = 1 << 8;
pub const HEALTH_FEAT_TOURNAMENT_ACTIVE: u32 = 1 << 9;

/// Quick 1-click presets for Hyper-Tachyon priority keys (0-indexed `libhmk` key positions).
pub const PERF_PRIORITY_PRESETS: &[(&str, &[usize])] = &[
    ("WASD", &[16, 29, 30, 31]),
    ("osu! L + '", &[37, 39]),
    ("osu! Z + X", &[42, 43]),
    ("4K D F J K", &[31, 32, 35, 36]),
];

/// Deserialize a `u64` bitmask from either a JSON integer or a decimal/`0x`-prefixed hex string
/// so Web backups containing keys `53..60` (which exceed JS `Number.MAX_SAFE_INTEGER`) import losslessly.
fn deserialize_u64_or_string<'de, D>(deserializer: D) -> std::result::Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct U64OrStringVisitor;

    impl<'de> serde::de::Visitor<'de> for U64OrStringVisitor {
        type Value = u64;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a u64 integer or a decimal/0x-hex string")
        }

        fn visit_u64<E>(self, v: u64) -> std::result::Result<u64, E> {
            Ok(v)
        }

        fn visit_i64<E>(self, v: i64) -> std::result::Result<u64, E>
        where
            E: serde::de::Error,
        {
            u64::try_from(v).map_err(|_| E::custom(format!("negative bitmask value {v}")))
        }

        fn visit_str<E>(self, v: &str) -> std::result::Result<u64, E>
        where
            E: serde::de::Error,
        {
            let s = v.trim();
            if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                u64::from_str_radix(hex, 16)
                    .map_err(|e| E::custom(format!("invalid hex bitmask {v:?}: {e}")))
            } else {
                s.parse::<u64>()
                    .map_err(|e| E::custom(format!("invalid decimal bitmask {v:?}: {e}")))
            }
        }
    }

    deserializer.deserialize_any(U64OrStringVisitor)
}

/// Onboard performance tuning for Custom Firmware v2.14+ (`0xEF` GET / `0xF0` SET, `PRF1` flash).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct PerfConfig {
    /// `false` = true smooth 0.10 mm gaming gate, `true` = raised smooth rest shield.
    pub anti_touch: bool,
    /// Enable Tachyon 2.0 interleaved priority-key scanning (up to 4 muxes) when Tachyon Mode is ON.
    pub hyper_tachyon: bool,
    /// v2.15+: Tournament Safe Mode (bit 2): disables SOCD Null-Bind, Macros & multi-action DKS
    /// for CS2 / Vanguard / FACEIT 1:1 compliance while keeping RT, 8K & Tachyon 2.0 active.
    #[serde(default)]
    pub tournament_safe: bool,
    /// Little-endian 64-bit bitmask of priority keys `0..60` (at most 8 keys across `<= 4` distinct muxes).
    #[serde(deserialize_with = "deserialize_u64_or_string")]
    pub priority_key_mask: u64,
}

impl PerfConfig {
    pub const fn flags(self) -> u8 {
        let mut f = 0u8;
        if self.anti_touch {
            f |= PERF_FLAG_ANTI_TOUCH;
        }
        if self.hyper_tachyon {
            f |= PERF_FLAG_HYPER_TACHYON;
        }
        if self.tournament_safe {
            f |= PERF_FLAG_TOURNAMENT_SAFE;
        }
        f
    }

    pub const fn priority_key_count(self) -> usize {
        (self.priority_key_mask & PERF_KEY_MASK_VALID).count_ones() as usize
    }

    pub const fn has_priority_key(self, key_idx: usize) -> bool {
        if key_idx >= NUM_KEYS {
            return false;
        }
        ((self.priority_key_mask >> key_idx) & 1) != 0
    }

    /// 8-bit bitmask of hardware mux states (`0..7`) occupied by the current priority keys.
    pub const fn distinct_priority_muxes(self) -> u8 {
        let valid = self.priority_key_mask & PERF_KEY_MASK_VALID;
        let mut mux_bits = 0u8;
        let mut k = 0;
        while k < NUM_KEYS {
            if ((valid >> k) & 1) != 0 {
                mux_bits |= 1u8 << Self::KEY_TO_MUX[k];
            }
            k += 1;
        }
        mux_bits
    }

    /// Count of distinct hardware mux groups spanned by the current priority keys (`0..=8`).
    pub const fn priority_mux_count(self) -> usize {
        self.distinct_priority_muxes().count_ones() as usize
    }

    /// True if `key_idx` is already selected OR can be added within both the `<= 8` key
    /// and `<= 4` distinct hardware mux caps.
    pub const fn can_add_priority_key(self, key_idx: usize) -> bool {
        if key_idx >= NUM_KEYS {
            return false;
        }
        if self.has_priority_key(key_idx) {
            return true;
        }
        if self.priority_key_count() >= PERF_MAX_PRIORITY_KEYS {
            return false;
        }
        let next_muxes = self.distinct_priority_muxes() | (1u8 << Self::KEY_TO_MUX[key_idx]);
        (next_muxes.count_ones() as usize) <= PERF_MAX_PRIORITY_MUXES
    }

    /// Toggle a single priority key (`0..61`). Returns `false` if the index is out of range
    /// or adding it would exceed `PERF_MAX_PRIORITY_KEYS` (8) or `PERF_MAX_PRIORITY_MUXES` (4).
    pub fn toggle_priority_key(&mut self, key_idx: usize) -> bool {
        if key_idx >= NUM_KEYS {
            return false;
        }
        let bit = 1u64 << key_idx;
        if (self.priority_key_mask & bit) != 0 {
            self.priority_key_mask &= !bit;
            true
        } else if self.can_add_priority_key(key_idx) {
            self.priority_key_mask |= bit;
            true
        } else {
            false
        }
    }

    /// Replace the priority key selection with valid indices (`0..61`), capped at 8 keys and `<= 4` muxes.
    pub fn set_priority_keys(&mut self, keys: &[usize]) {
        self.priority_key_mask = 0;
        for &k in keys {
            if k < NUM_KEYS && !self.has_priority_key(k) && self.can_add_priority_key(k) {
                self.priority_key_mask |= 1u64 << k;
            }
        }
    }

    /// Trim excess mux groups down to `PERF_MAX_PRIORITY_MUXES` (preserving lowest key indices first).
    pub fn trim_to_max_muxes(&mut self) {
        let keys = self.priority_keys();
        self.set_priority_keys(&keys);
    }

    /// Sorted list of selected priority key indices (`0..61`).
    pub fn priority_keys(self) -> Vec<usize> {
        let valid = self.priority_key_mask & PERF_KEY_MASK_VALID;
        (0..NUM_KEYS).filter(|&k| ((valid >> k) & 1) != 0).collect()
    }

    /// Exact hardware mux-group mapping (0..7) for each of the 61 keys on MAD60 HE V2.
    pub const KEY_TO_MUX: [u8; NUM_KEYS] = [
        1, 2, 6, 2, 6, 2, 6, 1, 2, 6, 2, 6, 6, 7, 2, 1, 4, 1, 4, 1, 4, 2, 1, 4, 1, 4, 4, 6, 3, 0,
        5, 0, 5, 0, 5, 7, 0, 5, 0, 7, 5, 4, 7, 3, 7, 3, 7, 5, 3, 7, 3, 0, 3, 6, 7, 3, 3, 5, 3, 0,
        1,
    ];

    /// 0-indexed keys wired to `PA7` (`ADC_CHANNEL_7`, `28.5 + 12.5 = 41` ADC cycles).
    /// All other 55 keys use `13.5 + 12.5 = 26` ADC cycles at 28 MHz.
    pub const PA7_KEYS: [usize; 6] = [13, 27, 40, 52, 59, 60];

    const fn is_pa7_key(key_idx: usize) -> bool {
        matches!(key_idx, 13 | 27 | 40 | 52 | 59 | 60)
    }

    /// Exact Loop 1/2 full-board sweep duration in microseconds for the current priority mask:
    /// hybrid 13.5/28.5 ADC sampling (26 cyc on 55 keys, 41 cyc on 6 PA7 keys @ 28 MHz),
    /// 16.0 us TMR3 settle + 0.35 us DMA ISR, and exact same-mux 12 ns `TMR3->swevt` fast-path.
    fn full_sweep_us(self) -> Option<f64> {
        const BASE_SWEEP_US: f64 =
            8.0 * 16.0 + 55.0 * (26.0 / 28.0) + 6.0 * (41.0 / 28.0) + 8.0 * 0.35;
        let valid = self.priority_key_mask & PERF_KEY_MASK_VALID;
        if valid == 0 {
            return None;
        }
        let mut fast_ch = [0u8; 8];
        let mut pa7_ch = [0u8; 8];
        let mut active_mux = [false; 8];
        for k in 0..NUM_KEYS {
            if ((valid >> k) & 1) != 0 {
                let m = Self::KEY_TO_MUX[k] as usize;
                active_mux[m] = true;
                if Self::is_pa7_key(k) {
                    pa7_ch[m] += 1;
                } else {
                    fast_ch[m] += 1;
                }
            }
        }
        let mut t_prio_sum = 0.0f64;
        for m in 0..8 {
            if active_mux[m] {
                t_prio_sum += 16.0
                    + 0.35
                    + (fast_ch[m] as f64) * (26.0 / 28.0)
                    + (pa7_ch[m] as f64) * (41.0 / 28.0);
            }
        }
        let mut same_mux_hits = 0u32;
        for bg in 0..8 {
            let mut last_mux = bg;
            for (p, &is_on) in active_mux.iter().enumerate() {
                if is_on && p != bg {
                    last_mux = p;
                }
            }
            if last_mux == (bg + 1) % 8 {
                same_mux_hits += 1;
            }
        }
        Some(BASE_SWEEP_US - (same_mux_hits as f64) * 16.0 + 7.0 * t_prio_sum)
    }

    /// Estimated Tachyon 2.0 priority scan rate in Hz based on actual hardware mux groups.
    pub fn estimated_priority_scan_hz(self) -> Option<u32> {
        self.full_sweep_us().map(|t| (8_000_000.0 / t).round() as u32)
    }

    /// Estimated background scan rate in Hz for non-priority keys (`5,245 Hz` with 0 priority keys).
    pub fn estimated_other_scan_hz(self) -> u32 {
        match self.full_sweep_us() {
            Some(t) => (1_000_000.0 / t).round() as u32,
            None => 5_245,
        }
    }

    /// Encode the 16-byte wire payload (`flags`, 7 zero bytes, LE `u64` `priority_key_mask`).
    pub fn to_wire(self) -> Result<[u8; PERF_CONFIG_WIRE_LEN]> {
        ensure!(
            (self.priority_key_mask & !PERF_KEY_MASK_VALID) == 0,
            "priority_key_mask sets reserved bits above key {}",
            NUM_KEYS - 1
        );
        let count = self.priority_key_count();
        ensure!(
            count <= PERF_MAX_PRIORITY_KEYS,
            "too many Tachyon 2.0 priority keys ({count} > {PERF_MAX_PRIORITY_KEYS})"
        );
        let muxes = self.priority_mux_count();
        ensure!(
            muxes <= PERF_MAX_PRIORITY_MUXES,
            "too many Tachyon 2.0 priority mux groups ({muxes} > {PERF_MAX_PRIORITY_MUXES})"
        );
        let mut out = [0u8; PERF_CONFIG_WIRE_LEN];
        out[0] = self.flags();
        out[8..16].copy_from_slice(&(self.priority_key_mask & PERF_KEY_MASK_VALID).to_le_bytes());
        Ok(out)
    }

    /// Decode the 16-byte wire payload (`flags`, 7 reserved bytes, LE `u64` `priority_key_mask`).
    /// Tolerates `> 4` muxes on decode so boards upgraded from v2.14 still load cleanly for trimming.
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        ensure!(
            buf.len() >= PERF_CONFIG_WIRE_LEN,
            "short PerfConfig payload ({} < {PERF_CONFIG_WIRE_LEN})",
            buf.len()
        );
        let flags = buf[0] & PERF_FLAGS_MASK;
        let mask = u64::from_le_bytes(buf[8..16].try_into().expect("8-byte mask slice"))
            & PERF_KEY_MASK_VALID;
        let count = mask.count_ones() as usize;
        ensure!(
            count <= PERF_MAX_PRIORITY_KEYS,
            "PerfConfig reply has {count} priority keys (max {PERF_MAX_PRIORITY_KEYS})"
        );
        Ok(Self {
            anti_touch: (flags & PERF_FLAG_ANTI_TOUCH) != 0,
            hyper_tachyon: (flags & PERF_FLAG_HYPER_TACHYON) != 0,
            tournament_safe: (flags & PERF_FLAG_TOURNAMENT_SAFE) != 0,
            priority_key_mask: mask,
        })
    }
}

/// Encode a `0xF0` (`CMD_SET_PERF_CONFIG`) Raw HID packet (17 bytes: opcode + 16-byte payload).
pub fn encode_perf_config_request(cfg: &PerfConfig) -> Result<[u8; 1 + PERF_CONFIG_WIRE_LEN]> {
    let mut req = [0u8; 1 + PERF_CONFIG_WIRE_LEN];
    req[0] = CMD_SET_PERF_CONFIG;
    req[1..].copy_from_slice(&cfg.to_wire()?);
    Ok(req)
}

/// Decode a `0xEF` (`CMD_GET_PERF_CONFIG`) Raw HID reply (`[0xEF, perf_config_t (16 B LE)]`).
pub fn decode_perf_config_reply(rep: &[u8]) -> Result<PerfConfig> {
    ensure!(
        rep.len() >= 1 + PERF_CONFIG_WIRE_LEN,
        "short CMD_GET_PERF_CONFIG reply ({} < {})",
        rep.len(),
        1 + PERF_CONFIG_WIRE_LEN
    );
    ensure!(
        rep[0] == CMD_GET_PERF_CONFIG,
        "unexpected CMD_GET_PERF_CONFIG opcode 0x{:02X}",
        rep[0]
    );
    PerfConfig::from_wire(&rep[1..1 + PERF_CONFIG_WIRE_LEN])
}

/// Extended v2.15+ hardware telemetry packed in `0xEE` reply bytes `17..=40` (`analog_health_ext_t`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BoardHealthExt {
    /// Measured scan/commit-to-USB IN latency in µs (`0` if SOF unlocked).
    pub scan_to_usb_us: u16,
    /// EP1 IN `t_IN` phase jitter EMA in `0.1 µs` units.
    pub sof_jitter_us_x10: u16,
    /// Session low-water mark `VDDA` in mV.
    pub min_vdda_mv: u16,
    /// Session wear-leveling consolidation/erase count.
    pub wl_erase_count: u32,
    /// 2.9 V PVM / brownout Flash-fence trip count.
    pub pvm_brownout_count: u16,
    /// Firmware capability & live anomaly bitflags (`HEALTH_FEAT_*`).
    pub fw_feature_flags: u32,
    /// Active Tachyon 2.0 priority muxes (`0..=4`).
    pub active_prio_muxes: u16,
    /// Live ratiometric VDDA gain (`32768 = 1.000×`).
    pub vdda_scale_q15: u16,
    /// Live NdFeB slow temperature span compensation in ppm.
    pub thermal_span_ppm: i16,
    pub reserved_ext: u16,
}

impl BoardHealthExt {
    pub fn sof_jitter_us(&self) -> f32 {
        self.sof_jitter_us_x10 as f32 / 10.0
    }

    pub fn min_vdda_v(&self) -> f32 {
        self.min_vdda_mv as f32 / 1000.0
    }

    pub fn vdda_scale(&self) -> f32 {
        if self.vdda_scale_q15 == 0 {
            1.0
        } else {
            self.vdda_scale_q15 as f32 / 32768.0
        }
    }

    pub const fn has_feature(&self, bit: u32) -> bool {
        (self.fw_feature_flags & bit) != 0
    }

    pub const fn sof_locked_now(&self) -> bool {
        self.has_feature(HEALTH_FEAT_SOF_LOCKED_NOW)
    }

    pub const fn tournament_active(&self) -> bool {
        self.has_feature(HEALTH_FEAT_TOURNAMENT_ACTIVE)
    }

    pub const fn magnetic_anomaly(&self) -> bool {
        self.has_feature(HEALTH_FEAT_MAGNETIC_ANOMALY)
    }

    pub const fn wl_ram_fallback(&self) -> bool {
        self.has_feature(HEALTH_FEAT_WL_RAM_FALLBACK)
    }
}

/// Live MCU & PCB analog health snapshot from firmware `0xEE` (`CMD_GET_HEALTH`, v2.11+).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardHealth {
    pub vdda_mv: u16,
    pub pb0_adc: u16,
    pub pa4_adc: u16,
    pub temp_deci_c: i16,
    pub sysclk_mhz: u16,
    pub brownout_active: bool,
    /// Firmware minor revision encoded in `analog_health_t.reserved` (`0` = v2.11, `12` = v2.12, `14` = v2.14, `15` = v2.15, ...).
    pub fw_minor: u8,
    pub frame_seq: u32,
    /// v2.15+ extended diagnostics decoded from bytes `17..=40` (`None` on `<= v2.14`).
    pub ext: Option<BoardHealthExt>,
}

impl BoardHealth {
    pub fn temp_c(&self) -> f32 {
        self.temp_deci_c as f32 / 10.0
    }

    pub fn vdda_v(&self) -> f32 {
        self.vdda_mv as f32 / 1000.0
    }
}

/// Decode a `0xEE` (`CMD_GET_HEALTH`) Raw HID reply (`[0xEE, analog_health_t (16 B LE), optional analog_health_ext_t (24 B LE)]`).
pub fn decode_health_reply(rep: &[u8]) -> Result<BoardHealth> {
    ensure!(
        rep.len() >= 17,
        "short CMD_GET_HEALTH reply ({} < 17)",
        rep.len()
    );
    ensure!(
        rep[0] == CMD_GET_HEALTH,
        "unexpected CMD_GET_HEALTH opcode 0x{:02X}",
        rep[0]
    );
    let fw_minor = rep[12];
    let ext = if fw_minor >= 15 && rep.len() >= 17 + HEALTH_EXT_WIRE_LEN {
        Some(BoardHealthExt {
            scan_to_usb_us: u16::from_le_bytes([rep[17], rep[18]]),
            sof_jitter_us_x10: u16::from_le_bytes([rep[19], rep[20]]),
            min_vdda_mv: u16::from_le_bytes([rep[21], rep[22]]),
            wl_erase_count: u32::from_le_bytes([rep[23], rep[24], rep[25], rep[26]]),
            pvm_brownout_count: u16::from_le_bytes([rep[27], rep[28]]),
            fw_feature_flags: u32::from_le_bytes([rep[29], rep[30], rep[31], rep[32]]),
            active_prio_muxes: u16::from_le_bytes([rep[33], rep[34]]),
            vdda_scale_q15: u16::from_le_bytes([rep[35], rep[36]]),
            thermal_span_ppm: i16::from_le_bytes([rep[37], rep[38]]),
            reserved_ext: u16::from_le_bytes([rep[39], rep[40]]),
        })
    } else {
        None
    };
    Ok(BoardHealth {
        vdda_mv: u16::from_le_bytes([rep[1], rep[2]]),
        pb0_adc: u16::from_le_bytes([rep[3], rep[4]]),
        pa4_adc: u16::from_le_bytes([rep[5], rep[6]]),
        temp_deci_c: i16::from_le_bytes([rep[7], rep[8]]),
        sysclk_mhz: u16::from_le_bytes([rep[9], rep[10]]),
        brownout_active: rep[11] != 0,
        fw_minor,
        frame_seq: u32::from_le_bytes([rep[13], rep[14], rep[15], rep[16]]),
        ext,
    })
}

pub const SWITCH_TYPE_DEFAULT: u8 = 4;
pub const SWITCH_TYPE_MIN: u8 = 3;
pub const SWITCH_TYPE_MAX: u8 = 9;

/// Sanitize a physical switch type ID for Custom Firmware v2.10+ (`3..=9`, else `4`).
/// Rejects broken Stock HE 1.01 IDs `10`/`11` and out-of-range values identically to MCU.
pub const fn sanitize_switch_type(id: u8) -> u8 {
    if id >= SWITCH_TYPE_MIN && id <= SWITCH_TYPE_MAX {
        id
    } else {
        SWITCH_TYPE_DEFAULT
    }
}

/// Encode a `0xED` (`CMD_SET_SWITCH_TYPES`) Raw HID payload (62 bytes: opcode + 61 sanitized IDs).
pub fn encode_switch_types_request(types: &[u8; NUM_KEYS]) -> [u8; 1 + NUM_KEYS] {
    let mut req = [0u8; 1 + NUM_KEYS];
    req[0] = CMD_SET_SWITCH_TYPES;
    let mut i = 0;
    while i < NUM_KEYS {
        req[1 + i] = sanitize_switch_type(types[i]);
        i += 1;
    }
    req
}

/// Decode a `0xEC` (`CMD_GET_SWITCH_TYPES`) Raw HID reply (`[0xEC, switch_types[0..60]]`).
pub fn decode_switch_types_reply(rep: &[u8]) -> Result<[u8; NUM_KEYS]> {
    ensure!(
        rep.len() > NUM_KEYS,
        "short CMD_GET_SWITCH_TYPES reply ({} < {})",
        rep.len(),
        1 + NUM_KEYS
    );
    ensure!(
        rep[0] == CMD_GET_SWITCH_TYPES,
        "unexpected CMD_GET_SWITCH_TYPES opcode 0x{:02X}",
        rep[0]
    );
    let mut out = [SWITCH_TYPE_DEFAULT; NUM_KEYS];
    for (dst, &src) in out.iter_mut().zip(&rep[1..1 + NUM_KEYS]) {
        *dst = sanitize_switch_type(src);
    }
    Ok(out)
}

pub const RGB_IND_CAPS_EN: u8 = 1 << 0;
pub const RGB_IND_FN_EN: u8 = 1 << 1;
pub const RGB_IND_FN_SMART_GROUPS: u8 = 1 << 2;
pub const RGB_IND_FN_DIM_UNMAPPED: u8 = 1 << 3;
pub const RGB_IND_SHOW_IN_TACHYON: u8 = 1 << 4;
pub const RGB_IND_ACTIVE_PROFILE: u8 = 1 << 5;
pub const RGB_IND_DEFAULT_FLAGS: u8 = 0x3F;
pub const RGB_INDICATORS_WIRE_LEN: usize = 26;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn to_u32(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub const fn from_u32(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
        }
    }
}

pub const RGB_BASE_MODES: &[(u8, &str)] = &[
    (0, "Off"),
    (1, "Solid"),
    (2, "Gradient"),
    (3, "Per-Key Paint"),
];

pub const RGB_FX_TYPES: &[(u8, &str)] = &[
    (0, "Off"),
    (1, "Rainbow Wave"),
    (2, "Dual Color Wave"),
    (3, "Breathing"),
    (4, "Reactive Fade"),
    (5, "Shockwave Ripple"),
    (6, "Live RT Depth Glow"),
];

pub const RGB_BLEND_MODES: &[(u8, &str)] = &[
    (0, "Alpha"),
    (1, "Add"),
    (2, "Screen"),
    (3, "Override"),
];

pub const RGB_DIRS: &[(u8, &str)] = &[
    (0, "Left -> Right"),
    (1, "Right -> Left"),
    (2, "Top -> Bottom"),
    (3, "Bottom -> Top"),
    (4, "Radial"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct LibhmkOptions {
    pub xinput_enabled: bool,
    pub high_polling_rate_enabled: bool,
    /// Preserves any unknown/reserved option bits (e.g. bit 1, bits 3..15) across read-modify-write.
    pub raw_extra: u16,
}

impl LibhmkOptions {
    pub fn from_raw(raw: u16) -> Self {
        Self {
            xinput_enabled: (raw & (1 << 0)) != 0,
            high_polling_rate_enabled: (raw & (1 << 2)) != 0,
            raw_extra: raw & !((1 << 0) | (1 << 2)),
        }
    }

    pub fn to_raw(self) -> u16 {
        let mut raw = self.raw_extra & !((1 << 0) | (1 << 2));
        if self.xinput_enabled {
            raw |= 1 << 0;
        }
        if self.high_polling_rate_enabled {
            raw |= 1 << 2;
        }
        raw
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RgbGlobalState {
    pub brightness: u8,
    pub brightness_unlock: bool,
    pub tachyon_mode: bool,
    pub preset_id: u8,
    pub base_mode: u8,
    pub base_dir: u8,
    pub base_color_a: RgbColor,
    pub base_color_b: RgbColor,
}

impl Default for RgbGlobalState {
    fn default() -> Self {
        Self {
            brightness: 166,
            brightness_unlock: false,
            tachyon_mode: false,
            preset_id: 0,
            base_mode: 1,
            base_dir: 0,
            base_color_a: RgbColor { r: 0x08, g: 0x60, b: 0x70 },
            base_color_b: RgbColor { r: 0x08, g: 0x60, b: 0x70 },
        }
    }
}

impl RgbGlobalState {
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        ensure!(buf.len() >= 12, "short RgbGlobalState payload ({} < 12)", buf.len());
        Ok(Self {
            brightness: buf[0],
            brightness_unlock: buf[1] != 0,
            tachyon_mode: buf[2] != 0,
            preset_id: buf[3],
            base_mode: buf[4],
            base_dir: buf[5],
            base_color_a: RgbColor::new(buf[6], buf[7], buf[8]),
            base_color_b: RgbColor::new(buf[9], buf[10], buf[11]),
        })
    }

    pub fn to_wire(&self) -> [u8; 12] {
        [
            self.brightness, self.brightness_unlock as u8, self.tachyon_mode as u8,
            self.preset_id, self.base_mode, self.base_dir,
            self.base_color_a.r, self.base_color_a.g, self.base_color_a.b,
            self.base_color_b.r, self.base_color_b.g, self.base_color_b.b,
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct RgbLayer {
    pub fx_type: u8,
    pub blend: u8,
    pub dir: u8,
    pub speed: u8,
    pub width: u8,
    pub opacity: u8,
    pub color_a: RgbColor,
    pub color_b: RgbColor,
}

impl RgbLayer {
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        ensure!(buf.len() >= 12, "short RgbLayer payload ({} < 12)", buf.len());
        Ok(Self {
            fx_type: buf[0], blend: buf[1], dir: buf[2], speed: buf[3], width: buf[4], opacity: buf[5],
            color_a: RgbColor::new(buf[6], buf[7], buf[8]),
            color_b: RgbColor::new(buf[9], buf[10], buf[11]),
        })
    }

    pub fn to_wire(&self) -> [u8; 12] {
        [
            self.fx_type, self.blend, self.dir, self.speed, self.width, self.opacity,
            self.color_a.r, self.color_a.g, self.color_a.b,
            self.color_b.r, self.color_b.g, self.color_b.b,
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RgbIndicators {
    pub flags: u8,
    pub caps_color: RgbColor,
    pub fn_layer_colors: [RgbColor; 3],
    pub group_nav_color: RgbColor,
    pub group_fkey_color: RgbColor,
    pub group_media_color: RgbColor,
    pub group_sys_color: RgbColor,
}

impl Default for RgbIndicators {
    fn default() -> Self {
        Self {
            flags: RGB_IND_DEFAULT_FLAGS,
            caps_color: RgbColor::new(0xFF, 0xFF, 0xFF),
            fn_layer_colors: [
                RgbColor::new(0x00, 0xD4, 0xFF),
                RgbColor::new(0xC0, 0x84, 0xFC),
                RgbColor::new(0x34, 0xD3, 0x99),
            ],
            group_nav_color: RgbColor::new(0xFF, 0xC4, 0x00),
            group_fkey_color: RgbColor::new(0x38, 0xBD, 0xF8),
            group_media_color: RgbColor::new(0x34, 0xD3, 0x99),
            group_sys_color: RgbColor::new(0xC0, 0x84, 0xFC),
        }
    }
}

impl RgbIndicators {
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        ensure!(
            buf.len() >= RGB_INDICATORS_WIRE_LEN,
            "short RgbIndicators payload ({} < {RGB_INDICATORS_WIRE_LEN})",
            buf.len()
        );
        let c = |off: usize| RgbColor::new(buf[off], buf[off + 1], buf[off + 2]);
        Ok(Self {
            flags: buf[0],
            caps_color: c(2),
            fn_layer_colors: [c(5), c(8), c(11)],
            group_nav_color: c(14),
            group_fkey_color: c(17),
            group_media_color: c(20),
            group_sys_color: c(23),
        })
    }

    pub fn to_wire(&self) -> [u8; RGB_INDICATORS_WIRE_LEN] {
        let mut out = [0u8; RGB_INDICATORS_WIRE_LEN];
        out[0] = self.flags;
        let colors = [
            self.caps_color,
            self.fn_layer_colors[0],
            self.fn_layer_colors[1],
            self.fn_layer_colors[2],
            self.group_nav_color,
            self.group_fkey_color,
            self.group_media_color,
            self.group_sys_color,
        ];
        for (i, c) in colors.iter().enumerate() {
            let off = 2 + i * 3;
            out[off] = c.r;
            out[off + 1] = c.g;
            out[off + 2] = c.b;
        }
        out
    }

    pub const fn caps_enabled(self) -> bool { (self.flags & RGB_IND_CAPS_EN) != 0 }
    pub const fn fn_enabled(self) -> bool { (self.flags & RGB_IND_FN_EN) != 0 }
    pub const fn smart_groups(self) -> bool { (self.flags & RGB_IND_FN_SMART_GROUPS) != 0 }
    pub const fn dim_unmapped(self) -> bool { (self.flags & RGB_IND_FN_DIM_UNMAPPED) != 0 }
    pub const fn show_in_tachyon(self) -> bool { (self.flags & RGB_IND_SHOW_IN_TACHYON) != 0 }
    pub const fn active_profile_highlight(self) -> bool { (self.flags & RGB_IND_ACTIVE_PROFILE) != 0 }

    pub fn set_flag(&mut self, bit: u8, on: bool) {
        if on {
            self.flags |= bit;
        } else {
            self.flags &= !bit;
        }
    }
}

pub const RGB_PRESETS: &[(u8, &str, &str)] = &[
    (0, "Wootility Amber + RT Glow", "Signature warm amber base that brightens to crisp white as you press each magnetic key."),
    (1, "Deep Teal + RT Glow", "Oceanic teal base with live cyan-to-gold Rapid Trigger travel glow."),
    (2, "Spectrum Wave + RT Spark", "Smooth 60 FPS rainbow wave layered with bright white live-press highlights."),
    (3, "Touch Only (Stealth RT)", "All keys dark until touched — lights up electric blue-to-magenta by press depth."),
    (4, "Synthwave Sunset + Ripple", "Hot-pink to electric-cyan gradient with gold shockwave ripples on every keypress."),
    (5, "Breathing Ember + Gold Trail", "Slow warm ember breathing layered with glowing golden reactive trails."),
    (6, "Real Tachyon Esports", "Static low-noise amber-white with Real Tachyon Mode ON (zero SPI LED traffic)."),
    (7, "Lights Out (Tachyon Stealth)", "All LEDs off with Real Tachyon Mode ON (minimum power draw and zero SPI traffic)."),
];

/// Mirror of firmware `rgb_apply_preset()` (`rgb_engine.c`) so RGB presets can be staged
/// cleanly in the GUI draft, previewed live, undone/redone, and written only on Save.
pub fn rgb_preset_config(preset_id: u8, brightness_unlock: bool) -> Option<(RgbGlobalState, [RgbLayer; RGB_MAX_LAYERS])> {
    let fx = |fx_type, blend, dir, speed, width, opacity, a: u32, b: u32| RgbLayer {
        fx_type, blend, dir, speed, width, opacity, color_a: RgbColor::from_u32(a), color_b: RgbColor::from_u32(b),
    };
    let mut st = RgbGlobalState {
        brightness: 166,
        brightness_unlock,
        tachyon_mode: false,
        preset_id,
        base_mode: 1,
        base_dir: 0,
        base_color_a: RgbColor::default(),
        base_color_b: RgbColor::default(),
    };
    let mut layers = [RgbLayer::default(); RGB_MAX_LAYERS];
    let solid = |st: &mut RgbGlobalState, hex: u32| {
        st.base_color_a = RgbColor::from_u32(hex);
        st.base_color_b = st.base_color_a;
    };
    match preset_id {
        0 => {
            solid(&mut st, 0x905C00);
            layers[0] = fx(6, 0, 0, 128, 128, 255, 0xFFC400, 0xFFFFFF);
        }
        1 => {
            solid(&mut st, 0x086070);
            layers[0] = fx(6, 0, 0, 128, 128, 255, 0x00FFCC, 0xFFD000);
        }
        2 => {
            st.base_mode = 0;
            layers[0] = fx(1, 3, 0, 96, 200, 220, 0, 0);
            layers[1] = fx(6, 1, 0, 128, 128, 255, 0x808080, 0xFFFFFF);
        }
        3 => {
            st.brightness = 178;
            st.base_mode = 0;
            layers[0] = fx(6, 3, 0, 128, 128, 255, 0x00C0FF, 0xFF20B0);
        }
        4 => {
            st.base_mode = 2;
            st.base_color_a = RgbColor::from_u32(0xFF1E8E);
            st.base_color_b = RgbColor::from_u32(0x00D4FF);
            layers[0] = fx(5, 1, 4, 144, 36, 255, 0xFFE040, 0x401060);
        }
        5 => {
            solid(&mut st, 0x550808);
            layers[0] = fx(3, 0, 0, 48, 128, 180, 0xFF3800, 0x700A0A);
            layers[1] = fx(4, 1, 0, 128, 128, 255, 0xFFD040, 0x902000);
        }
        6 => {
            st.brightness = 140;
            st.tachyon_mode = true;
            solid(&mut st, 0xFFB820);
        }
        7 => {
            st.brightness = 0;
            st.tachyon_mode = true;
            st.base_mode = 0;
        }
        _ => return None,
    }
    Some((st, layers))
}

/// Convert physical millimeters (`0.00..travel_mm`) to libhmk's `0..255` travel units.
/// Uses `f64` arithmetic (eliminating `f32` decimal drift such as `3.4_f32` > 3.4) so
/// exact half-steps like `0.50 / 3.4 * 255.0 = 37.5` round cleanly to `38` instead of `37`.
pub fn mm_to_dist_for(mm: f32, travel_mm: f32) -> u8 {
    let max_f32 = travel_mm.max(0.1);
    let max_t = ((max_f32 as f64) * 1000.0).round() / 1000.0;
    let m = ((mm.clamp(0.0, max_f32) as f64) * 10000.0).round() / 10000.0;
    ((m / max_t) * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Convert libhmk's `0..255` travel units to physical millimeters (`0.00..travel_mm`).
pub fn dist_to_mm_for(d: u8, travel_mm: f32) -> f32 {
    (d as f32 / 255.0) * travel_mm.max(0.1)
}

/// Display-friendly setting readback for a `0..255` actuation/RT distance in millimeters.
/// Strictly monotonic over `0..=255` and round-trips every `0.05 mm` value cleanly
/// across `3.4 / 3.5 / 4.0 mm` switches without bouncing (e.g. `0.50 -> 0.49`).
pub fn display_mm_for(d: u8, travel_mm: f32) -> f32 {
    let max_t = ((travel_mm.max(0.1) as f64) * 1000.0).round() / 1000.0;
    let exact = (d as f64 / 255.0) * max_t;
    let snap05 = (exact * 20.0).round() / 20.0;
    if mm_to_dist_for(snap05 as f32, travel_mm) == d {
        snap05 as f32
    } else {
        (exact * 100.0).round() as f32 / 100.0
    }
}

/// Convert millimeters (0.00..4.00 mm) to libhmk's 0..255 travel units.
pub fn mm_to_dist(mm: f32) -> u8 {
    mm_to_dist_for(mm, 4.0)
}

/// Convert libhmk's 0..255 travel units to millimeters (0.00..4.00 mm).
pub fn dist_to_mm(d: u8) -> f32 {
    dist_to_mm_for(d, 4.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Actuation {
    pub actuation_point: u8,
    pub rt_down: u8,
    pub rt_up: u8,
    pub continuous: bool,
}

impl Default for Actuation {
    fn default() -> Self {
        Self {
            actuation_point: 128, // ~2.0 mm
            rt_down: 0,
            rt_up: 0,
            continuous: false,
        }
    }
}

impl Actuation {
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        if buf.len() < 4 {
            bail!("short Actuation payload ({} < 4)", buf.len());
        }
        Ok(Self {
            actuation_point: buf[0],
            rt_down: buf[1],
            rt_up: buf[2],
            continuous: buf[3] != 0,
        })
    }

    pub fn to_wire(&self) -> [u8; 4] {
        [
            self.actuation_point,
            self.rt_down,
            self.rt_up,
            if self.continuous { 1 } else { 0 },
        ]
    }
}

/// High-resolution physical actuation & Rapid Trigger configuration (`ACT2`, v2.15+, `0xF1`/`0xF2`).
/// Stores exact `0.005 mm` (5 µm) physical units (`0..=800` = `0.000..=4.000 mm`) in 4 packed bytes,
/// giving lossless `0.01 mm` increments (`2 × 5 µm`) across every switch travel curve.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ActuationHd {
    /// Physical actuation point in `0.005 mm` units (`2..=800` => `0.010..=4.000 mm`).
    pub act_5um: u16,
    /// Rapid Trigger press sensitivity in `0.005 mm` units (`0` = disabled, `1..=800`).
    pub rt_down_5um: u16,
    /// Rapid Trigger release sensitivity in `0.005 mm` units (`0` = mirror `rt_down_5um`, `1..=800`).
    pub rt_up_5um: u16,
    pub continuous: bool,
}

impl Default for ActuationHd {
    fn default() -> Self {
        Self {
            act_5um: 400, // 2.00 mm
            rt_down_5um: 0,
            rt_up_5um: 0,
            continuous: false,
        }
    }
}

impl ActuationHd {
    pub const fn is_packed_valid(raw: u32) -> bool {
        ((raw >> 31) & 1) != 0
    }

    pub const fn from_packed(raw: u32) -> Self {
        Self {
            act_5um: (raw & 0x3FF) as u16,
            rt_down_5um: ((raw >> 10) & 0x3FF) as u16,
            rt_up_5um: ((raw >> 20) & 0x3FF) as u16,
            continuous: ((raw >> 30) & 1) != 0,
        }
    }

    pub fn to_packed(self) -> Result<u32> {
        ensure!(
            (ACT2_MIN_ACT_UNITS..=ACT2_MAX_UNITS).contains(&self.act_5um),
            "act_5um {} out of range ({ACT2_MIN_ACT_UNITS}..={ACT2_MAX_UNITS})",
            self.act_5um
        );
        ensure!(
            self.rt_down_5um <= ACT2_MAX_UNITS && self.rt_up_5um <= ACT2_MAX_UNITS,
            "rt sensitivity out of range (down={}, up={}, max={ACT2_MAX_UNITS})",
            self.rt_down_5um,
            self.rt_up_5um
        );
        Ok((self.act_5um as u32)
            | ((self.rt_down_5um as u32) << 10)
            | ((self.rt_up_5um as u32) << 20)
            | (if self.continuous { 1u32 << 30 } else { 0 })
            | (1u32 << 31))
    }

    /// Convert physical millimeters (`0.000..=4.000 mm`) to `0.005 mm` (5 µm) units (`0..=800`).
    pub fn mm_to_5um(mm: f32) -> u16 {
        (((mm.clamp(0.0, 4.0) as f64) * 200.0).round() as u16).min(ACT2_MAX_UNITS)
    }

    /// Convert `0.005 mm` (5 µm) units (`0..=800`) to physical millimeters (`0.000..=4.000 mm`).
    pub fn five_um_to_mm(u: u16) -> f32 {
        (u as f32) * ACT2_UNIT_MM
    }

    /// Convert legacy 8-bit `Actuation` to `ActuationHd` using the exact firmware rounding rule
    /// `u5 = (d_u8 * max_um + 637) / 1275`.
    pub fn from_legacy(a: Actuation, travel_mm: f32) -> Self {
        let max_um = ((travel_mm.max(0.1) as f64) * 1000.0).round() as u32;
        let conv = |d: u8| -> u16 {
            if d == 0 {
                0
            } else {
                (((d as u32 * max_um + 637) / 1275) as u16).clamp(1, ACT2_MAX_UNITS)
            }
        };
        Self {
            act_5um: conv(a.actuation_point).max(ACT2_MIN_ACT_UNITS),
            rt_down_5um: conv(a.rt_down),
            rt_up_5um: conv(a.rt_up),
            continuous: a.continuous,
        }
    }

    /// Project `ActuationHd` onto the closest legacy 8-bit `Actuation` for a given switch travel.
    pub fn to_legacy(self, travel_mm: f32) -> Actuation {
        let act_d = mm_to_dist_for(Self::five_um_to_mm(self.act_5um), travel_mm).max(1);
        let rt_down = if self.rt_down_5um == 0 {
            0
        } else {
            mm_to_dist_for(Self::five_um_to_mm(self.rt_down_5um), travel_mm).max(1)
        };
        let rt_up = if self.rt_up_5um == 0 {
            0
        } else {
            mm_to_dist_for(Self::five_um_to_mm(self.rt_up_5um), travel_mm).max(1)
        };
        Actuation {
            actuation_point: act_d,
            rt_down,
            rt_up,
            continuous: self.continuous,
        }
    }
}

/// Encode a `0xF2` (`CMD_SET_ACTUATION_HD`) packet (`[0xF2, profile, offset, len, len × u32 LE]`).
pub fn encode_actuation_hd_range(profile: u8, offset: usize, slice: &[ActuationHd]) -> Result<Vec<u8>> {
    ensure!(
        (profile as usize) < NUM_PROFILES,
        "profile {profile} out of range (0..{NUM_PROFILES})"
    );
    ensure!(
        !slice.is_empty()
            && slice.len() <= ACT2_KEYS_PER_PACKET
            && offset.checked_add(slice.len()).is_some_and(|end| end <= NUM_KEYS),
        "encode_actuation_hd_range(off={offset}, len={}) out of range",
        slice.len()
    );
    let mut req = Vec::with_capacity(4 + slice.len() * 4);
    req.extend_from_slice(&[CMD_SET_ACTUATION_HD, profile, offset as u8, slice.len() as u8]);
    for &item in slice {
        req.extend_from_slice(&item.to_packed()?.to_le_bytes());
    }
    Ok(req)
}

/// Decode a `0xF1` (`CMD_GET_ACTUATION_HD`) reply chunk (`[0xF1, 15 × u32 LE]`).
/// Returns `(ActuationHd, valid_bit)` pairs for `count` keys.
pub fn decode_actuation_hd_chunk(rep: &[u8], count: usize) -> Result<Vec<(ActuationHd, bool)>> {
    ensure!(
        count <= ACT2_KEYS_PER_PACKET,
        "actuation_hd chunk count {count} > {ACT2_KEYS_PER_PACKET}"
    );
    ensure!(
        rep.len() >= 1 + count * 4,
        "short CMD_GET_ACTUATION_HD reply ({} < {})",
        rep.len(),
        1 + count * 4
    );
    ensure!(
        rep[0] == CMD_GET_ACTUATION_HD,
        "unexpected CMD_GET_ACTUATION_HD opcode 0x{:02X}",
        rep[0]
    );
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let b = 1 + i * 4;
        let raw = u32::from_le_bytes([rep[b], rep[b + 1], rep[b + 2], rep[b + 3]]);
        let hd = ActuationHd::from_packed(raw);
        let valid = ActuationHd::is_packed_valid(raw);
        if valid {
            ensure!(
                hd.act_5um <= ACT2_MAX_UNITS
                    && hd.rt_down_5um <= ACT2_MAX_UNITS
                    && hd.rt_up_5um <= ACT2_MAX_UNITS,
                "invalid ACT2 entry at index {i}: {hd:?}"
            );
        }
        out.push((hd, valid));
    }
    Ok(out)
}

/// Decode a `0xF3` (`CMD_ANALOG_INFO_HD`) reply chunk (`[0xF3, 15 × { u16 LE adc_filtered, u16 LE distance_um }]`).
pub fn decode_analog_hd_chunk(rep: &[u8], count: usize) -> Result<Vec<(u16, u16)>> {
    ensure!(
        count <= ANALOG_HD_KEYS_PER_PACKET,
        "analog_hd chunk count {count} > {ANALOG_HD_KEYS_PER_PACKET}"
    );
    ensure!(
        rep.len() >= 1 + count * 4,
        "short CMD_ANALOG_INFO_HD reply ({} < {})",
        rep.len(),
        1 + count * 4
    );
    ensure!(
        rep[0] == CMD_ANALOG_INFO_HD,
        "unexpected CMD_ANALOG_INFO_HD opcode 0x{:02X}",
        rep[0]
    );
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let b = 1 + i * 4;
        let adc = u16::from_le_bytes([rep[b], rep[b + 1]]);
        let dist_um = u16::from_le_bytes([rep[b + 2], rep[b + 3]]);
        out.push((adc, dist_um));
    }
    Ok(out)
}

pub const AK_TYPE_NONE: u8 = 0;
pub const AK_TYPE_NULL_BIND: u8 = 1;
pub const AK_TYPE_DKS: u8 = 2;
pub const AK_TYPE_TAP_HOLD: u8 = 3;
pub const AK_TYPE_TOGGLE: u8 = 4;
pub const AK_TYPE_MACRO: u8 = 5;

pub const NULL_BIND_BEHAVIORS: &[(u8, &str, &str)] = &[
    (0, "SOCD: Last Input", "Whichever of the two opposing keys was pressed most recently wins."),
    (1, "SOCD: Key 1 Priority", "Primary key always wins when both keys are pressed together."),
    (2, "SOCD: Key 2 Priority", "Secondary key always wins when both keys are pressed together."),
    (3, "SOCD: Neutral", "Pressing both keys together cancels both (releases to neutral)."),
    (4, "Rappy Snappy (Depth)", "Wooting-style Rappy Snappy: whichever key is pressed deeper wins in real time!"),
];

pub const DKS_ACTIONS: &[(u8, &str)] = &[
    (0, "Hold"),
    (1, "Press"),
    (2, "Release"),
    (3, "Tap"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AdvancedKeyData {
    None,
    NullBind {
        secondary_key: u8,
        behavior: u8,
        bottom_out_point: u8,
    },
    Dks {
        keycodes: [u8; 4],
        bitmap: [u8; 4],
        bottom_out_point: u8,
    },
    TapHold {
        tap_keycode: u8,
        hold_keycode: u8,
        tapping_term: u16,
        hold_on_other_key_press: bool,
    },
    Toggle {
        keycode: u8,
        tapping_term: u16,
    },
    Macro {
        head: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AdvancedKey {
    pub layer: u8,
    pub key: u8,
    pub data: AdvancedKeyData,
}

impl Default for AdvancedKey {
    fn default() -> Self {
        Self { layer: 0, key: 0, data: AdvancedKeyData::None }
    }
}

impl AdvancedKey {
    pub fn kind_id(&self) -> u8 {
        match self.data {
            AdvancedKeyData::None => AK_TYPE_NONE,
            AdvancedKeyData::NullBind { .. } => AK_TYPE_NULL_BIND,
            AdvancedKeyData::Dks { .. } => AK_TYPE_DKS,
            AdvancedKeyData::TapHold { .. } => AK_TYPE_TAP_HOLD,
            AdvancedKeyData::Toggle { .. } => AK_TYPE_TOGGLE,
            AdvancedKeyData::Macro { .. } => AK_TYPE_MACRO,
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self.data {
            AdvancedKeyData::None => "Empty",
            AdvancedKeyData::NullBind { behavior: 4, .. } => "Rappy Snappy",
            AdvancedKeyData::NullBind { .. } => "SOCD / Null Bind",
            AdvancedKeyData::Dks { .. } => "DKS (4-Stage)",
            AdvancedKeyData::TapHold { .. } => "Tap-Hold (Mod-Tap)",
            AdvancedKeyData::Toggle { .. } => "Toggle Key",
            AdvancedKeyData::Macro { .. } => "On-Key Macro",
        }
    }

    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        if buf.len() < ADV_KEY_WIRE_LEN {
            bail!("short AdvancedKey payload ({} < {ADV_KEY_WIRE_LEN})", buf.len());
        }
        let layer = buf[0];
        let key = buf[1];
        let data = match buf[2] {
            AK_TYPE_NULL_BIND => AdvancedKeyData::NullBind {
                secondary_key: buf[3],
                behavior: buf[4],
                bottom_out_point: buf[5],
            },
            AK_TYPE_DKS => AdvancedKeyData::Dks {
                keycodes: [buf[3], buf[4], buf[5], buf[6]],
                bitmap: [buf[7], buf[8], buf[9], buf[10]],
                bottom_out_point: buf[11],
            },
            AK_TYPE_TAP_HOLD => AdvancedKeyData::TapHold {
                tap_keycode: buf[3],
                hold_keycode: buf[4],
                tapping_term: u16::from_le_bytes([buf[5], buf[6]]),
                hold_on_other_key_press: buf[7] != 0,
            },
            AK_TYPE_TOGGLE => AdvancedKeyData::Toggle {
                keycode: buf[3],
                tapping_term: u16::from_le_bytes([buf[4], buf[5]]),
            },
            AK_TYPE_MACRO => AdvancedKeyData::Macro { head: buf[3] },
            _ => AdvancedKeyData::None,
        };
        Ok(Self { layer, key, data })
    }

    pub fn to_wire(&self) -> [u8; ADV_KEY_WIRE_LEN] {
        let mut out = [0u8; ADV_KEY_WIRE_LEN];
        out[0] = self.layer;
        out[1] = self.key;
        out[2] = self.kind_id();
        match self.data {
            AdvancedKeyData::None => {}
            AdvancedKeyData::NullBind { secondary_key, behavior, bottom_out_point } => {
                out[3] = secondary_key;
                out[4] = behavior;
                out[5] = bottom_out_point;
            }
            AdvancedKeyData::Dks { keycodes, bitmap, bottom_out_point } => {
                out[3..7].copy_from_slice(&keycodes);
                out[7..11].copy_from_slice(&bitmap);
                out[11] = bottom_out_point;
            }
            AdvancedKeyData::TapHold { tap_keycode, hold_keycode, tapping_term, hold_on_other_key_press } => {
                out[3] = tap_keycode;
                out[4] = hold_keycode;
                out[5..7].copy_from_slice(&tapping_term.to_le_bytes());
                out[7] = if hold_on_other_key_press { 1 } else { 0 };
            }
            AdvancedKeyData::Toggle { keycode, tapping_term } => {
                out[3] = keycode;
                out[4..6].copy_from_slice(&tapping_term.to_le_bytes());
            }
            AdvancedKeyData::Macro { head } => {
                out[3] = head;
            }
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MacroNode {
    pub keycode: u8,
    pub action: u8, // 0=None, 1=Press, 2=Tap, 3=Release
    pub delay: u16, // 0..8191 ms
    pub next: u8,   // 0..127 or 0xFF (MACRO_NODE_NONE)
}

impl Default for MacroNode {
    fn default() -> Self {
        Self { keycode: 0, action: 0, delay: 0, next: MACRO_NODE_NONE }
    }
}

impl MacroNode {
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        if buf.len() < MACRO_NODE_WIRE_LEN {
            bail!("short MacroNode payload ({} < {MACRO_NODE_WIRE_LEN})", buf.len());
        }
        let packed = u16::from_le_bytes([buf[1], buf[2]]);
        Ok(Self {
            keycode: buf[0],
            action: (packed & 0x07) as u8,
            delay: (packed >> 3) & 0x1FFF,
            next: buf[3],
        })
    }

    pub fn to_wire(&self) -> [u8; MACRO_NODE_WIRE_LEN] {
        let packed = ((self.action as u16) & 0x07) | ((self.delay.min(0x1FFF)) << 3);
        let b = packed.to_le_bytes();
        [self.keycode, b[0], b[1], self.next]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct GamepadOptions {
    pub analog_curve: [[u8; 2]; 4],
    pub keyboard_enabled: bool,
    pub gamepad_override: bool,
    pub square_joystick: bool,
    pub snappy_joystick: bool,
}

impl Default for GamepadOptions {
    fn default() -> Self {
        Self {
            analog_curve: [[10, 0], [90, 85], [170, 170], [245, 255]],
            keyboard_enabled: true,
            gamepad_override: true,
            square_joystick: false,
            snappy_joystick: true,
        }
    }
}

impl GamepadOptions {
    pub fn from_wire(buf: &[u8]) -> Result<Self> {
        if buf.len() < 9 {
            bail!("short GamepadOptions payload ({} < 9)", buf.len());
        }
        let mut curve = [[0u8; 2]; 4];
        for i in 0..4 {
            curve[i] = [buf[i * 2], buf[i * 2 + 1]];
        }
        let flags = buf[8];
        Ok(Self {
            analog_curve: curve,
            keyboard_enabled: (flags & (1 << 0)) != 0,
            gamepad_override: (flags & (1 << 1)) != 0,
            square_joystick: (flags & (1 << 2)) != 0,
            snappy_joystick: (flags & (1 << 3)) != 0,
        })
    }

    pub fn to_wire(&self) -> [u8; 9] {
        let mut out = [0u8; 9];
        for i in 0..4 {
            out[i * 2] = self.analog_curve[i][0];
            out[i * 2 + 1] = self.analog_curve[i][1];
        }
        let mut flags = 0u8;
        if self.keyboard_enabled { flags |= 1 << 0; }
        if self.gamepad_override { flags |= 1 << 1; }
        if self.square_joystick { flags |= 1 << 2; }
        if self.snappy_joystick { flags |= 1 << 3; }
        out[8] = flags;
        out
    }
}

pub const GAMEPAD_BUTTONS: &[(u8, &str)] = &[
    (0, "None"), (1, "A"), (2, "B"), (3, "X"), (4, "Y"),
    (5, "D-Up"), (6, "D-Down"), (7, "D-Left"), (8, "D-Right"),
    (9, "Start"), (10, "Back"), (11, "Home"), (12, "L-Stick Click"), (13, "R-Stick Click"),
    (14, "LB"), (15, "RB"),
    (16, "L-Stick Up"), (17, "L-Stick Down"), (18, "L-Stick Left"), (19, "L-Stick Right"),
    (20, "R-Stick Up"), (21, "R-Stick Down"), (22, "R-Stick Left"), (23, "R-Stick Right"),
    (24, "LT (Analog)"), (25, "RT (Analog)"),
];

/// Safe `libhmk` keycodes grouped for the Wootility-style Remap & Advanced Key pickers.
/// Intentionally excludes `SP_BOOT (0xD4)` so a key cannot accidentally reboot into bootloader.
pub const KEYCODE_GROUPS: &[(&str, &[(u8, &str)])] = &[
    (
        "Letters & Numbers",
        &[
            (0x02, "A"), (0x03, "B"), (0x04, "C"), (0x05, "D"), (0x06, "E"), (0x07, "F"),
            (0x08, "G"), (0x09, "H"), (0x0A, "I"), (0x0B, "J"), (0x0C, "K"), (0x0D, "L"),
            (0x0E, "M"), (0x0F, "N"), (0x10, "O"), (0x11, "P"), (0x12, "Q"), (0x13, "R"),
            (0x14, "S"), (0x15, "T"), (0x16, "U"), (0x17, "V"), (0x18, "W"), (0x19, "X"),
            (0x1A, "Y"), (0x1B, "Z"), (0x1C, "1"), (0x1D, "2"), (0x1E, "3"), (0x1F, "4"),
            (0x20, "5"), (0x21, "6"), (0x22, "7"), (0x23, "8"), (0x24, "9"), (0x25, "0"),
        ],
    ),
    (
        "Core & Navigation",
        &[
            (0x27, "Esc"), (0x29, "Tab"), (0x37, "Caps"), (0x2A, "Space"), (0x26, "Enter"),
            (0x28, "Bksp"), (0x4A, "Del"), (0x47, "Ins"), (0x48, "Home"), (0x4B, "End"),
            (0x49, "PgUp"), (0x4C, "PgDn"), (0x50, "Up"), (0x4F, "Down"), (0x4E, "Left"),
            (0x4D, "Right"), (0x33, "`"), (0x2B, "-"), (0x2C, "="), (0x2D, "["), (0x2E, "]"),
            (0x2F, "\\"), (0x31, ";"), (0x32, "'"), (0x34, ","), (0x35, "."), (0x36, "/"),
            (0x44, "PrtSc"), (0x63, "Menu"),
        ],
    ),
    (
        "Modifiers & F-Keys",
        &[
            (0x7B, "L-Ctrl"), (0x7C, "L-Shift"), (0x7D, "L-Alt"), (0x7E, "L-Win"),
            (0x7F, "R-Ctrl"), (0x80, "R-Shift"), (0x81, "R-Alt"), (0x82, "R-Win"),
            (0x38, "F1"), (0x39, "F2"), (0x3A, "F3"), (0x3B, "F4"), (0x3C, "F5"), (0x3D, "F6"),
            (0x3E, "F7"), (0x3F, "F8"), (0x40, "F9"), (0x41, "F10"), (0x42, "F11"), (0x43, "F12"),
        ],
    ),
    (
        "Media & Mouse",
        &[
            (0x8C, "Play/Pause"), (0x89, "Next"), (0x8A, "Prev"), (0x8B, "Stop"),
            (0x86, "Mute"), (0x87, "Vol+"), (0x88, "Vol-"), (0x97, "Bright+"), (0x98, "Bright-"),
            (0x9B, "Mouse 1"), (0x9C, "Mouse 2"), (0x9D, "Mouse 3"), (0x9E, "Mouse 4"), (0x9F, "Mouse 5"),
        ],
    ),
    (
        "Layers, Profiles & Special",
        &[
            (0x00, "None"), (0x01, "Trans"),
            (0xC1, "Fn L1"), (0xC2, "Fn L2"), (0xC3, "Fn L3"), (0xD1, "Layer Lock"),
            (0xC8, "Prof 1"), (0xC9, "Prof 2"), (0xCA, "Prof 3"), (0xCB, "Prof 4"),
            (0xD2, "Prof Swap"), (0xD3, "Prof Next"), (0xD0, "Key Lock"),
        ],
    ),
];

pub fn kc_name(code: u8) -> &'static str {
    for &(_, items) in KEYCODE_GROUPS {
        for &(c, name) in items {
            if c == code {
                return name;
            }
        }
    }
    match code {
        0xC0 => "Fn L0",
        0xD4 => "Boot (Blocked)",
        _ => "?",
    }
}

pub fn gamepad_btn_name(btn: u8) -> &'static str {
    GAMEPAD_BUTTONS
        .iter()
        .find(|&&(id, _)| id == btn)
        .map(|&(_, n)| n)
        .unwrap_or("None")
}

/// Per-key calibration span state from firmware `0xE9` (`COMMAND_GET_KEY_CALIBRATION`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct KeyCalInfo {
    /// Current runtime bottom-out span (`adc_bottom_out_value - adc_rest_value`).
    pub live_span: u16,
    /// Persisted flash span (`eeconfig->bottom_out_threshold[k]`; `0` = not saved yet).
    pub saved_span: u16,
}

impl KeyCalInfo {
    pub fn is_saved(self) -> bool {
        self.saved_span > 0
    }

    /// Minimum ADC-count expansion above `saved_span` before flagging a real
    /// switch swap (absorbs normal gaming press-force flex and thermal drift).
    pub const UNSAVED_EXPANSION_MIN_COUNTS: u16 = 120;

    /// True when the key auto-expanded in RAM (e.g. swapped to a longer/stronger switch)
    /// significantly beyond what is saved in flash.
    pub fn is_unsaved_expansion(self) -> bool {
        let margin = (self.saved_span / 10).max(Self::UNSAVED_EXPANSION_MIN_COUNTS);
        self.saved_span > 0 && self.live_span > self.saved_span.saturating_add(margin)
    }

    pub fn needs_calibration(self) -> bool {
        !self.is_saved() || self.is_unsaved_expansion()
    }
}

/// Snapshot of live custom `libhmk` firmware status for the GUI.
#[derive(Clone, Debug, PartialEq)]
pub struct LibhmkStatus {
    pub version: u16,
    pub profile: u8,
    pub options: LibhmkOptions,
    pub keymaps: [[u8; NUM_KEYS]; NUM_LAYERS],
    pub actuation: [Actuation; NUM_KEYS],
    /// v2.15+ high-resolution physical `0.005 mm` actuation/RT map (`0xF1`/`0xF2`). `None` on `<= v2.14`.
    pub actuation_hd: Option<[ActuationHd; NUM_KEYS]>,
    pub advanced_keys: [AdvancedKey; NUM_ADVANCED_KEYS],
    pub macros: [MacroNode; NUM_MACRO_NODES],
    pub gamepad_buttons: [u8; NUM_KEYS],
    pub gamepad_options: GamepadOptions,
    pub rgb: Option<RgbGlobalState>,
    pub layers: [RgbLayer; RGB_MAX_LAYERS],
    pub per_key: [RgbColor; RGB_LED_COUNT],
    pub indicators: Option<RgbIndicators>,
    pub key_cal: Option<[KeyCalInfo; NUM_KEYS]>,
    pub switch_types: Option<[u8; NUM_KEYS]>,
    pub health: Option<BoardHealth>,
    pub perf_config: Option<PerfConfig>,
    pub measured_scan_hz: Option<f64>,
}

impl LibhmkStatus {
    /// True when the connected keyboard supports native `0.005 mm` / `0.01 mm` `ACT2` opcodes (`0xF1`/`0xF2`).
    pub const fn supports_actuation_hd(&self) -> bool {
        self.actuation_hd.is_some()
    }

    /// True when the connected keyboard supports `PERF_FLAG_TOURNAMENT_SAFE` (v2.15+).
    pub fn supports_tournament_safe(&self) -> bool {
        self.health.is_some_and(|h| {
            h.fw_minor >= 15
                || h.ext.is_some_and(|e| e.has_feature(HEALTH_FEAT_TOURNAMENT_SAFE_AVAIL))
        }) || self.actuation_hd.is_some()
    }

    pub fn key_actuation_mm(&self, key_idx: usize, travel_mm: f32) -> f32 {
        if let Some(hd) = self.actuation_hd.as_ref() {
            ActuationHd::five_um_to_mm(hd[key_idx].act_5um)
        } else {
            display_mm_for(self.actuation[key_idx].actuation_point, travel_mm)
        }
    }

    pub fn key_rt_enabled(&self, key_idx: usize) -> bool {
        if let Some(hd) = self.actuation_hd.as_ref() {
            hd[key_idx].rt_down_5um > 0
        } else {
            self.actuation[key_idx].rt_down > 0
        }
    }

    pub fn key_rt_continuous(&self, key_idx: usize) -> bool {
        if let Some(hd) = self.actuation_hd.as_ref() {
            hd[key_idx].rt_down_5um > 0 && hd[key_idx].continuous
        } else {
            self.actuation[key_idx].rt_down > 0 && self.actuation[key_idx].continuous
        }
    }

    pub fn key_rt_down_mm(&self, key_idx: usize, travel_mm: f32) -> Option<f32> {
        if let Some(hd) = self.actuation_hd.as_ref() {
            let d = hd[key_idx].rt_down_5um;
            (d > 0).then(|| ActuationHd::five_um_to_mm(d))
        } else {
            let d = self.actuation[key_idx].rt_down;
            (d > 0).then(|| display_mm_for(d, travel_mm))
        }
    }

    pub fn key_rt_up_mm(&self, key_idx: usize, travel_mm: f32) -> Option<f32> {
        if let Some(hd) = self.actuation_hd.as_ref() {
            let h = hd[key_idx];
            (h.rt_down_5um > 0).then(|| {
                let u = if h.rt_up_5um > 0 { h.rt_up_5um } else { h.rt_down_5um };
                ActuationHd::five_um_to_mm(u)
            })
        } else {
            let a = self.actuation[key_idx];
            (a.rt_down > 0).then(|| {
                let u = if a.rt_up > 0 { a.rt_up } else { a.rt_down };
                display_mm_for(u, travel_mm)
            })
        }
    }

    pub fn key_rt_is_split(&self, key_idx: usize) -> bool {
        if let Some(hd) = self.actuation_hd.as_ref() {
            let h = hd[key_idx];
            h.rt_down_5um > 0 && h.rt_up_5um > 0 && h.rt_up_5um != h.rt_down_5um
        } else {
            let a = self.actuation[key_idx];
            a.rt_down > 0 && a.rt_up > 0 && a.rt_up != a.rt_down
        }
    }

    /// Detect the Custom Firmware release string from probed HID capabilities.
    pub fn detected_release_version(&self) -> Option<String> {
        if let Some(h) = self.health {
            if h.fw_minor >= 12 {
                Some(format!("v2.{}", h.fw_minor))
            } else if self.actuation_hd.is_some() {
                Some("v2.15".to_string())
            } else {
                Some("v2.11".to_string())
            }
        } else if self.actuation_hd.is_some() {
            Some("v2.15".to_string())
        } else if self.perf_config.is_some() {
            Some("v2.14".to_string())
        } else if self.switch_types.is_some() {
            Some("v2.10".to_string())
        } else if self.indicators.is_some() {
            Some("v2.09".to_string())
        } else if self.key_cal.is_some() {
            Some("v2.04–v2.08".to_string())
        } else if self.rgb.is_some() {
            Some("v2.00–v2.03".to_string())
        } else {
            None
        }
    }

    /// True when all user-editable settings match `other` (ignoring read-only `version`/`key_cal`/`health`/`measured_scan_hz` and active `profile`).
    pub fn settings_eq(&self, other: &Self) -> bool {
        let act_eq = match (&self.actuation_hd, &other.actuation_hd) {
            (Some(a), Some(b)) => a == b,
            _ => self.actuation == other.actuation,
        };
        self.options == other.options
            && self.keymaps == other.keymaps
            && act_eq
            && self.advanced_keys == other.advanced_keys
            && self.macros == other.macros
            && self.gamepad_buttons == other.gamepad_buttons
            && self.gamepad_options == other.gamepad_options
            && self.rgb == other.rgb
            && self.layers == other.layers
            && self.per_key == other.per_key
            && self.indicators == other.indicators
            && self.perf_config == other.perf_config
    }

    /// Count of individual unsaved setting changes from `self` (stored) to `draft`.
    pub fn change_count(&self, draft: &Self) -> usize {
        fn diff<T: PartialEq>(a: &[T], b: &[T]) -> usize {
            a.iter().zip(b).filter(|(x, y)| x != y).count()
        }
        let act_diff = match (&self.actuation_hd, &draft.actuation_hd) {
            (Some(a), Some(b)) => diff(a, b),
            _ => diff(&self.actuation, &draft.actuation),
        };
        usize::from(self.options != draft.options)
            + act_diff
            + diff(&self.gamepad_buttons, &draft.gamepad_buttons)
            + diff(&self.per_key, &draft.per_key)
            + (0..NUM_LAYERS).map(|l| diff(&self.keymaps[l], &draft.keymaps[l])).sum::<usize>()
            + diff(&self.advanced_keys, &draft.advanced_keys)
            + usize::from(self.macros != draft.macros)
            + usize::from(self.gamepad_options != draft.gamepad_options)
            + usize::from(self.rgb != draft.rgb)
            + diff(&self.layers, &draft.layers)
            + usize::from(self.indicators != draft.indicators)
            + usize::from(self.perf_config != draft.perf_config)
    }
}

pub const LIBHMK_BACKUP_FORMAT_VERSION: u32 = 1;
pub const LIBHMK_BACKUP_KIND: &str = "custom-libhmk";

/// Per-profile snapshot inside [`LibhmkBackup`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LibhmkProfileBackup {
    pub actuation: Vec<Actuation>,      // 61 keys
    /// v2.15+ high-resolution physical `0.005 mm` actuation/RT map (61 keys). Optional for backwards-compat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actuation_hd: Option<Vec<ActuationHd>>,
    pub keymaps: Vec<Vec<u8>>,          // 4 x 61
    pub advanced_keys: Vec<AdvancedKey>,// 32 slots
    pub gamepad_buttons: Vec<u8>,       // 61 keys
    pub gamepad_options: GamepadOptions,
    /// Per-profile macro pool (128 nodes). Optional so backups with only
    /// top-level `LibhmkBackup::macros` still deserialize and restore cleanly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macros: Option<Vec<MacroNode>>,
}

/// Versioned full-keyboard JSON backup for Custom `libhmk` firmware (all 4 profiles + global settings + RGB).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LibhmkBackup {
    pub format_version: u32,                // 1
    pub kind: String,                       // "custom-libhmk"
    pub created_at: String,                 // ISO-8601 or timestamp string
    pub firmware_version: u16,
    pub active_profile: u8,                 // 0..4
    pub options: LibhmkOptions,
    pub macros: Vec<MacroNode>,             // 128 macro nodes (active profile snapshot / fallback)
    pub profiles: Vec<LibhmkProfileBackup>, // all 4 profiles (P1..P4)
    pub rgb: Option<RgbGlobalState>,
    pub rgb_layers: Vec<RgbLayer>,          // 4 layers (empty when rgb is None)
    pub rgb_per_key: Vec<RgbColor>,         // 61 keys (empty when rgb is None)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rgb_indicators: Option<RgbIndicators>,
    #[serde(default)]
    pub switch_types: Option<Vec<u8>>,      // optional 61 per-key GUI switch travel types
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perf_config: Option<PerfConfig>,    // optional v2.14+ Anti-Touch & Hyper-Tachyon config
}

impl LibhmkBackup {
    /// Validate backup schema, lengths, analog curve monotonicity, and `SP_BOOT (0xD4)` safety
    /// before touching the keyboard.
    pub fn validate(&self) -> Result<()> {
        let check_len = |got: usize, exp: usize, what: &str| -> Result<()> {
            ensure!(got == exp, "{what} length {got} invalid (expected {exp})");
            Ok(())
        };
        ensure!(
            self.format_version == LIBHMK_BACKUP_FORMAT_VERSION,
            "unsupported backup format_version {} (expected {LIBHMK_BACKUP_FORMAT_VERSION})",
            self.format_version
        );
        ensure!(self.kind == LIBHMK_BACKUP_KIND, "unexpected backup kind {:?} (expected {LIBHMK_BACKUP_KIND:?})", self.kind);
        ensure!((self.active_profile as usize) < NUM_PROFILES, "active_profile {} out of range (0..{NUM_PROFILES})", self.active_profile);
        check_len(self.macros.len(), NUM_MACRO_NODES, "macros")?;
        for (idx, node) in self.macros.iter().enumerate() {
            validate_macro_node_sp_boot(node).with_context(|| format!("backup macro node {idx}"))?;
        }
        check_len(self.profiles.len(), NUM_PROFILES, "profiles")?;
        for (p, prof) in self.profiles.iter().enumerate() {
            let pn = p + 1;
            check_len(prof.actuation.len(), NUM_KEYS, &format!("profile {pn} actuation"))?;
            if let Some(hd) = &prof.actuation_hd {
                check_len(hd.len(), NUM_KEYS, &format!("profile {pn} actuation_hd"))?;
                for (k, entry) in hd.iter().enumerate() {
                    entry.to_packed().with_context(|| format!("profile {pn} actuation_hd key {k}"))?;
                }
            }
            check_len(prof.keymaps.len(), NUM_LAYERS, &format!("profile {pn} keymaps layer count"))?;
            for (l, layer) in prof.keymaps.iter().enumerate() {
                check_len(layer.len(), NUM_KEYS, &format!("profile {pn} keymap layer {l}"))?;
            }
            check_len(prof.advanced_keys.len(), NUM_ADVANCED_KEYS, &format!("profile {pn} advanced_keys"))?;
            for (s, ak) in prof.advanced_keys.iter().enumerate() {
                validate_advanced_key_sp_boot(ak).with_context(|| format!("profile {pn} advanced key slot {s}"))?;
            }
            check_len(prof.gamepad_buttons.len(), NUM_KEYS, &format!("profile {pn} gamepad_buttons"))?;
            let c = prof.gamepad_options.analog_curve;
            ensure!(
                c[0][0] < c[1][0] && c[1][0] < c[2][0] && c[2][0] < c[3][0],
                "profile {pn} gamepad analog_curve X points must be strictly increasing"
            );
            if let Some(pm) = &prof.macros {
                check_len(pm.len(), NUM_MACRO_NODES, &format!("profile {pn} macros"))?;
                for (idx, node) in pm.iter().enumerate() {
                    validate_macro_node_sp_boot(node).with_context(|| format!("profile {pn} macro node {idx}"))?;
                }
            }
        }
        if self.rgb.is_some() {
            check_len(self.rgb_layers.len(), RGB_MAX_LAYERS, "rgb_layers")?;
            check_len(self.rgb_per_key.len(), RGB_LED_COUNT, "rgb_per_key")?;
        }
        if let Some(sw) = &self.switch_types {
            check_len(sw.len(), NUM_KEYS, "switch_types")?;
        }
        if let Some(pc) = &self.perf_config {
            ensure!(
                (pc.priority_key_mask & !PERF_KEY_MASK_VALID) == 0,
                "perf_config priority_key_mask sets reserved bits above key {}",
                NUM_KEYS - 1
            );
            ensure!(
                pc.priority_key_count() <= PERF_MAX_PRIORITY_KEYS,
                "perf_config has {} priority keys (max {PERF_MAX_PRIORITY_KEYS})",
                pc.priority_key_count()
            );
            ensure!(
                pc.priority_mux_count() <= PERF_MAX_PRIORITY_MUXES,
                "perf_config spans {} priority muxes (max {PERF_MAX_PRIORITY_MUXES})",
                pc.priority_mux_count()
            );
        }
        Ok(())
    }

    /// Verify all 4 profiles × 4 keymap layers against the keyboard's existing keymaps,
    /// preserving any already-present `SP_BOOT (0xD4)` (e.g. Fn Layer 1 `\`) while blocking
    /// any newly injected `SP_BOOT (0xD4)` keycode.
    pub fn validate_keymaps_against(
        &self,
        current_keymaps: &[[[u8; NUM_KEYS]; NUM_LAYERS]; NUM_PROFILES],
    ) -> Result<()> {
        for (p, prof) in self.profiles.iter().enumerate() {
            for (l, layer) in prof.keymaps.iter().enumerate() {
                let target: [u8; NUM_KEYS] = layer
                    .as_slice()
                    .try_into()
                    .map_err(|_| anyhow!("profile {} keymap layer {l} length invalid", p + 1))?;
                validate_keymap_sp_boot(Some(&current_keymaps[p][l]), &target)
                    .with_context(|| format!("profile {} keymap layer {l}", p + 1))?;
            }
        }
        Ok(())
    }

    /// Plain-English single-line summary for UI backup cards & restore previews.
    pub fn summary(&self) -> String {
        let active_idx = self.active_profile as usize;
        let rt_active = self
            .profiles
            .get(active_idx)
            .map(|p| p.actuation.iter().filter(|a| a.rt_down > 0).count())
            .unwrap_or(0);
        let rt_total: usize = self
            .profiles
            .iter()
            .map(|p| p.actuation.iter().filter(|a| a.rt_down > 0).count())
            .sum();
        let adv_keys: usize = self
            .profiles
            .iter()
            .map(|p| p.advanced_keys.iter().filter(|ak| ak.kind_id() != AK_TYPE_NONE).count())
            .sum();
        let macro_nodes: usize = if self.profiles.iter().any(|p| p.macros.is_some()) {
            self.profiles
                .iter()
                .map(|p| {
                    p.macros
                        .as_deref()
                        .unwrap_or(&[])
                        .iter()
                        .filter(|n| n.action != 0)
                        .count()
                })
                .sum()
        } else {
            self.macros.iter().filter(|n| n.action != 0).count()
        };
        let rt_str = if rt_active == rt_total {
            format!("{rt_active} RT {}", if rt_active == 1 { "key" } else { "keys" })
        } else {
            format!("{rt_active} RT {} ({rt_total} across profiles)", if rt_active == 1 { "key" } else { "keys" })
        };
        let adv_str = format!("{adv_keys} Advanced {}", if adv_keys == 1 { "Key" } else { "Keys" });
        let macro_str = format!("{macro_nodes} Macro {}", if macro_nodes == 1 { "step" } else { "steps" });
        let rgb_desc = match self.rgb {
            None => "Off / Unsupported".to_string(),
            Some(st) => {
                let base = RGB_BASE_MODES
                    .iter()
                    .find(|&&(id, _)| id == st.base_mode)
                    .map(|&(_, name)| name)
                    .unwrap_or("Custom");
                let active_fx = self.rgb_layers.iter().filter(|l| l.fx_type != 0).count();
                let tachyon = if st.tachyon_mode { ", Tachyon" } else { "" };
                if active_fx > 0 {
                    format!("{base} + {active_fx} FX{tachyon}")
                } else {
                    format!("{base}{tachyon}")
                }
            }
        };
        let perf_desc = match self.perf_config {
            Some(pc) => {
                let mut parts = Vec::new();
                if pc.anti_touch {
                    parts.push("Anti-Touch".to_string());
                }
                if pc.hyper_tachyon {
                    parts.push(format!("Tachyon 2.0 ({} keys)", pc.priority_key_count()));
                }
                if pc.tournament_safe {
                    parts.push("Tournament Safe".to_string());
                }
                if parts.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", parts.join(", "))
                }
            }
            None => String::new(),
        };
        format!(
            "Profile P{} active ({} profiles) · {rt_str} · {adv_str} · {macro_str} · RGB: {rgb_desc}{perf_desc}",
            self.active_profile.saturating_add(1),
            self.profiles.len()
        )
    }
}

pub struct LibhmkDevice {
    dev: HidDevice,
    pub product: String,
}

impl LibhmkDevice {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("init hidapi")?;
        Self::open_with(&api)
    }

    pub fn open_with(api: &HidApi) -> Result<Self> {
        let info = api
            .device_list()
            .find(|d| {
                d.vendor_id() == NORMAL_VID
                    && d.product_id() == LIBHMK_PID
                    && d.usage_page() == LIBHMK_USAGE_PAGE
                    && d.usage() == LIBHMK_USAGE
            })
            .ok_or_else(|| anyhow!("Custom libhmk keyboard (373B:1123 FFAB/AB) not found"))?;
        let product = info.product_string().unwrap_or("MAD60 HE V2 (libhmk)").to_string();
        let dev = info.open_device(api).context("opening libhmk Raw HID")?;
        // Drain any stale queued HID reports left over from a prior interrupted transfer.
        let mut junk = [0u8; 65];
        for _ in 0..32 {
            match dev.read_timeout(&mut junk, 5) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        Ok(Self { dev, product })
    }

    fn xfer_with_timeout(&self, req: &[u8], timeout_ms: u64) -> Result<[u8; 64]> {
        if req.is_empty() {
            bail!("empty libhmk request");
        }
        if req.len() > 64 {
            bail!("libhmk request too long ({} > 64 bytes)", req.len());
        }
        let expected_cmd = req[0];
        let mut out = [0u8; 65];
        out[0] = 0x00;
        out[1..1 + req.len()].copy_from_slice(req);
        self.dev.write(&out).context("writing to libhmk Raw HID")?;

        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        let mut inp = [0u8; 65];
        loop {
            let rem = deadline.saturating_duration_since(std::time::Instant::now());
            if rem.is_zero() {
                bail!("libhmk Raw HID did not answer cmd 0x{expected_cmd:02X}");
            }
            let wait_ms = rem.as_millis().clamp(1, i32::MAX as u128) as i32;
            let n = self.dev.read_timeout(&mut inp, wait_ms).context("reading from libhmk Raw HID")?;
            if n == 0 {
                bail!("libhmk Raw HID did not answer cmd 0x{expected_cmd:02X}");
            }
            let slice = if n == 65 && inp[0] == 0x00 {
                &inp[1..65]
            } else if n >= 64 {
                &inp[..64]
            } else {
                bail!("short libhmk Raw HID reply ({n} < 64 bytes) for cmd 0x{expected_cmd:02X}");
            };
            if slice[0] == expected_cmd || slice[0] == CMD_UNKNOWN {
                let mut reply = [0u8; 64];
                reply.copy_from_slice(slice);
                return Ok(reply);
            }
            // Discard stale out-of-order reply from an earlier interrupted request and keep waiting.
        }
    }

    fn xfer_expect(&self, req: &[u8], label: &str) -> Result<[u8; 64]> {
        self.xfer_expect_timeout(req, 1500, label)
    }

    fn xfer_expect_timeout(&self, req: &[u8], timeout_ms: u64, label: &str) -> Result<[u8; 64]> {
        let rep = self.xfer_with_timeout(req, timeout_ms)?;
        ensure!(rep[0] == req[0], "{label} rejected (0x{:02X})", rep[0]);
        Ok(rep)
    }

    fn xfer_opt(&self, req: &[u8], timeout_ms: u64, label: &str) -> Result<Option<[u8; 64]>> {
        let rep = self.xfer_with_timeout(req, timeout_ms)?;
        if rep[0] == CMD_UNKNOWN {
            Ok(None)
        } else if rep[0] == req[0] {
            Ok(Some(rep))
        } else {
            bail!("{label} rejected (0x{:02X})", rep[0]);
        }
    }

    fn read_chunked_bytes<const TOTAL: usize>(&self, cmd: u8, profile: u8, label: &str) -> Result<[u8; TOTAL]> {
        let mut raw = [0u8; TOTAL];
        let mut off = 0usize;
        while off < TOTAL {
            let ob = (off as u16).to_le_bytes();
            let rep = self.xfer_expect(&[cmd, profile, ob[0], ob[1], 0], &format!("{label}(p={profile}, off={off})"))?;
            let n = (rep[1] as usize).min(TOTAL - off).min(62);
            ensure!(n > 0, "{label} returned empty chunk at offset {off}");
            raw[off..off + n].copy_from_slice(&rep[2..2 + n]);
            off += n;
        }
        Ok(raw)
    }

    fn write_chunked_u16(&self, cmd: u8, profile: u8, byte_off: u16, payload: &[u8], label: &str) -> Result<()> {
        let ob = byte_off.to_le_bytes();
        let mut req = [0u8; 64];
        req[..5].copy_from_slice(&[cmd, profile, ob[0], ob[1], payload.len() as u8]);
        req[5..5 + payload.len()].copy_from_slice(payload);
        self.xfer_expect(&req[..5 + payload.len()], label)?;
        Ok(())
    }

    pub fn reboot(&self) -> Result<()> {
        let mut out = [0u8; 65];
        out[1] = CMD_REBOOT;
        self.dev.write(&out).context("sending libhmk reboot command")?;
        Ok(())
    }

    /// Re-sample resting Hall-effect baselines on-MCU (~500 ms blocking with WDT feeds).
    pub fn recalibrate(&self) -> Result<()> {
        self.xfer_expect_timeout(&[CMD_RECALIBRATE], 2500, "recalibrate")?;
        Ok(())
    }

    /// Persist learned per-key bottom-out thresholds to wear-leveled flash.
    pub fn save_calibration_threshold(&self) -> Result<()> {
        self.xfer_expect(&[CMD_SAVE_CALIBRATION_THRESHOLD], "save_calibration_threshold")?;
        Ok(())
    }

    /// Reset bottom-out (and on v2.04+, rest baseline) calibration strictly for the listed
    /// 0-indexed `libhmk` keys (`0..61`), leaving all other keys untouched (`0xE8`).
    /// Returns `Ok(false)` gracefully if the connected firmware doesn't support `0xE8` yet.
    pub fn reset_key_calibration(&self, keys: &[u8]) -> Result<bool> {
        let req = build_reset_key_cal_packet(keys)?;
        Ok(self.xfer_opt(&req, 2000, "reset_key_calibration")?.is_some())
    }

    /// Read per-key calibration state (live vs saved ADC span) via `0xE9` (firmware v2.04+).
    /// Returns `Ok(None)` gracefully on older firmware that doesn't implement `0xE9`.
    pub fn get_key_calibration(&self) -> Result<Option<[KeyCalInfo; NUM_KEYS]>> {
        let mut out = [KeyCalInfo::default(); NUM_KEYS];
        for &(offset, count) in &[(0usize, 15usize), (15, 15), (30, 15), (45, 15), (60, 1)] {
            let Some(rep) = self.xfer_opt(&[CMD_GET_KEY_CALIBRATION, offset as u8], 1500, &format!("get_key_calibration(off={offset})"))? else {
                return Ok(None);
            };
            for i in 0..count {
                let b = 1 + i * 4;
                out[offset + i] = KeyCalInfo {
                    live_span: u16::from_le_bytes([rep[b], rep[b + 1]]),
                    saved_span: u16::from_le_bytes([rep[b + 2], rep[b + 3]]),
                };
            }
        }
        Ok(Some(out))
    }

    pub fn firmware_version(&self) -> Result<u16> {
        let rep = self.xfer_expect(&[CMD_FIRMWARE_VERSION], "firmware_version")?;
        Ok(u16::from_le_bytes([rep[1], rep[2]]))
    }

    pub fn get_profile(&self) -> Result<u8> {
        Ok(self.xfer_expect(&[CMD_GET_PROFILE], "get_profile")?[1])
    }

    pub fn get_options(&self) -> Result<LibhmkOptions> {
        let rep = self.xfer_expect(&[CMD_GET_OPTIONS], "get_options")?;
        Ok(LibhmkOptions::from_raw(u16::from_le_bytes([rep[1], rep[2]])))
    }

    pub fn set_options(&self, opts: LibhmkOptions) -> Result<()> {
        let b = opts.to_raw().to_le_bytes();
        self.xfer_expect(&[CMD_SET_OPTIONS, b[0], b[1]], "set_options")?;
        Ok(())
    }

    pub fn analog_info_array(&self) -> Result<[(u16, u8); NUM_KEYS]> {
        let mut out = [(0u16, 0u8); NUM_KEYS];
        for offset in [0u8, 21, 42] {
            let rep = self.xfer_expect(&[CMD_ANALOG_INFO, offset], "analog_info")?;
            let count = (NUM_KEYS - offset as usize).min(21);
            for i in 0..count {
                let b = 1 + i * 3;
                out[offset as usize + i] = (u16::from_le_bytes([rep[b], rep[b + 1]]), rep[b + 2]);
            }
        }
        Ok(out)
    }

    pub fn analog_info(&self) -> Result<Vec<(u16, u8)>> {
        Ok(self.analog_info_array()?.to_vec())
    }

    /// Read v2.15+ live `1 µm` analog travel & filtered ADC via `0xF3` (`CMD_ANALOG_INFO_HD`).
    /// Returns `Ok(None)` cleanly on `<= v2.14` firmware (`CMD_UNKNOWN` = `0xFF`).
    pub fn analog_info_hd_array(&self) -> Result<Option<[(u16, u16); NUM_KEYS]>> {
        let mut out = [(0u16, 0u16); NUM_KEYS];
        for (chunk_idx, &(offset, count)) in
            [(0usize, 15usize), (15, 15), (30, 15), (45, 15), (60, 1)].iter().enumerate()
        {
            let rep = if chunk_idx == 0 {
                let Some(r) = self.xfer_opt(&[CMD_ANALOG_INFO_HD, offset as u8], 1500, "analog_info_hd(0)")? else {
                    return Ok(None);
                };
                r
            } else {
                self.xfer_expect(&[CMD_ANALOG_INFO_HD, offset as u8], &format!("analog_info_hd({offset})"))?
            };
            let decoded = decode_analog_hd_chunk(&rep, count)?;
            for (i, sample) in decoded.into_iter().enumerate() {
                out[offset + i] = sample;
            }
        }
        Ok(Some(out))
    }

    pub fn rgb_get_state_opt(&self) -> Result<Option<RgbGlobalState>> {
        self.xfer_opt(&[CMD_RGB_GET_STATE], 1500, "rgb_get_state")?
            .map(|rep| RgbGlobalState::from_wire(&rep[1..13]))
            .transpose()
    }

    pub fn rgb_get_state(&self) -> Result<RgbGlobalState> {
        self.rgb_get_state_opt()?
            .ok_or_else(|| anyhow!("RGB extension not supported (0x{CMD_UNKNOWN:02X})"))
    }

    pub fn rgb_set_state(&self, st: &RgbGlobalState) -> Result<()> {
        let mut req = [0u8; 13];
        req[0] = CMD_RGB_SET_STATE;
        req[1..13].copy_from_slice(&st.to_wire());
        self.xfer_expect(&req, "rgb_set_state")?;
        Ok(())
    }

    pub fn rgb_get_layer(&self, idx: u8) -> Result<RgbLayer> {
        let rep = self.xfer_expect(&[CMD_RGB_GET_LAYER, idx], &format!("rgb_get_layer({idx})"))?;
        RgbLayer::from_wire(&rep[1..13])
    }

    pub fn rgb_set_layer(&self, idx: u8, layer: &RgbLayer) -> Result<()> {
        let mut req = [0u8; 14];
        req[0] = CMD_RGB_SET_LAYER;
        req[1] = idx;
        req[2..14].copy_from_slice(&layer.to_wire());
        self.xfer_expect(&req, &format!("rgb_set_layer({idx})"))?;
        Ok(())
    }

    pub fn rgb_get_per_key(&self) -> Result<[RgbColor; RGB_LED_COUNT]> {
        let mut out = [RgbColor::default(); RGB_LED_COUNT];
        for &(offset, count) in &[(0u8, 20u8), (20, 20), (40, 20), (60, 1)] {
            let rep = self.xfer_expect(&[CMD_RGB_GET_PER_KEY, offset, count], &format!("rgb_get_per_key({offset}, {count})"))?;
            for i in 0..count as usize {
                let b = 1 + i * 3;
                out[offset as usize + i] = RgbColor::new(rep[b], rep[b + 1], rep[b + 2]);
            }
        }
        Ok(out)
    }

    pub fn rgb_set_per_key_range(&self, offset: usize, colors: &[RgbColor]) -> Result<()> {
        ensure!(
            !colors.is_empty()
                && colors.len() <= 20
                && offset.checked_add(colors.len()).is_some_and(|end| end <= RGB_LED_COUNT),
            "rgb_set_per_key_range({offset}, {}) out of range",
            colors.len()
        );
        let mut req = [0u8; 64];
        req[..3].copy_from_slice(&[CMD_RGB_SET_PER_KEY, offset as u8, colors.len() as u8]);
        for (i, &c) in colors.iter().enumerate() {
            req[3 + i * 3..6 + i * 3].copy_from_slice(&[c.r, c.g, c.b]);
        }
        self.xfer_expect(&req[..3 + colors.len() * 3], &format!("rgb_set_per_key({offset}, {})", colors.len()))?;
        Ok(())
    }

    pub fn rgb_set_per_key(&self, colors: &[RgbColor; RGB_LED_COUNT]) -> Result<()> {
        for &(offset, count) in &[(0usize, 20usize), (20, 20), (40, 20), (60, 1)] {
            self.rgb_set_per_key_range(offset, &colors[offset..offset + count])?;
        }
        Ok(())
    }

    pub fn rgb_apply_preset(&self, preset_id: u8) -> Result<()> {
        self.xfer_expect(&[CMD_RGB_APPLY_PRESET, preset_id], &format!("rgb_apply_preset({preset_id})"))?;
        Ok(())
    }

    /// Read v2.09+ Caps Lock & Fn Layer RGB indicators (`0xEA`).
    /// Returns `Ok(None)` cleanly on older firmware (`CMD_UNKNOWN`).
    pub fn rgb_get_indicators(&self) -> Result<Option<RgbIndicators>> {
        self.xfer_opt(&[CMD_RGB_GET_INDICATORS], 1500, "rgb_get_indicators")?
            .map(|rep| RgbIndicators::from_wire(&rep[1..1 + RGB_INDICATORS_WIRE_LEN]))
            .transpose()
    }

    /// Write v2.09+ Caps Lock & Fn Layer RGB indicators (`0xEB`).
    pub fn rgb_set_indicators(&self, ind: &RgbIndicators) -> Result<()> {
        let mut req = [0u8; 1 + RGB_INDICATORS_WIRE_LEN];
        req[0] = CMD_RGB_SET_INDICATORS;
        req[1..].copy_from_slice(&ind.to_wire());
        self.xfer_expect(&req, "rgb_set_indicators")?;
        Ok(())
    }

    /// Read v2.10+ onboard per-key physical switch types (`0xEC`).
    /// Returns `Ok(None)` cleanly on `< v2.10` firmware (`CMD_UNKNOWN` = `0xFF`).
    pub fn get_switch_types(&self) -> Result<Option<[u8; NUM_KEYS]>> {
        self.xfer_opt(&[CMD_GET_SWITCH_TYPES], 1500, "get_switch_types")?
            .map(|rep| decode_switch_types_reply(&rep))
            .transpose()
    }

    /// Write v2.10+ onboard per-key physical switch types (`0xED`).
    /// Sanitizes each slot (`3..=9`, else `4`) before transmitting.
    pub fn set_switch_types(&self, types: &[u8; NUM_KEYS]) -> Result<()> {
        let req = encode_switch_types_request(types);
        self.xfer_expect(&req, "set_switch_types")?;
        Ok(())
    }

    /// Read v2.11+ live MCU & PCB analog health snapshot (`0xEE`).
    /// Returns `Ok(None)` cleanly on `<= v2.10` firmware (`CMD_UNKNOWN` = `0xFF`).
    pub fn get_health(&self) -> Result<Option<BoardHealth>> {
        self.xfer_opt(&[CMD_GET_HEALTH], 1500, "get_health")?
            .map(|rep| decode_health_reply(&rep))
            .transpose()
    }

    /// Read v2.14+ onboard performance tuning (`0xEF`).
    /// Returns `Ok(None)` cleanly on `<= v2.13` firmware (`CMD_UNKNOWN` = `0xFF`).
    pub fn get_perf_config(&self) -> Result<Option<PerfConfig>> {
        self.xfer_opt(&[CMD_GET_PERF_CONFIG], 1500, "get_perf_config")?
            .map(|rep| decode_perf_config_reply(&rep))
            .transpose()
    }

    /// Write v2.14+ onboard performance tuning (`0xF0`).
    pub fn set_perf_config(&self, cfg: &PerfConfig) -> Result<()> {
        let req = encode_perf_config_request(cfg)?;
        self.xfer_expect(&req, "set_perf_config")?;
        Ok(())
    }

    /// Sample `0xEE` health twice over `window_ms` (clamped to `50..=2000` ms)
    /// to compute the live MCU analog scan rate in Hz from `frame_seq`.
    pub fn measure_health(&self, window_ms: u64) -> Result<Option<(BoardHealth, Option<f64>)>> {
        let Some(h1) = self.get_health()? else {
            return Ok(None);
        };
        let t1 = std::time::Instant::now();
        std::thread::sleep(std::time::Duration::from_millis(window_ms.clamp(50, 2000)));
        let Some(h2) = self.get_health()? else {
            return Ok(None);
        };
        let dt = t1.elapsed().as_secs_f64();
        let df = h2.frame_seq.wrapping_sub(h1.frame_seq);
        let hz = (dt > 0.01 && df > 0).then(|| df as f64 / dt);
        Ok(Some((h2, hz)))
    }

    pub fn set_profile(&self, profile: u8) -> Result<()> {
        ensure!((profile as usize) < NUM_PROFILES, "profile {profile} out of range (0..{NUM_PROFILES})");
        self.xfer_expect(&[CMD_SET_PROFILE, profile], &format!("set_profile({profile})"))?;
        Ok(())
    }

    pub fn reset_profile(&self, profile: u8) -> Result<()> {
        ensure!((profile as usize) < NUM_PROFILES, "profile {profile} out of range (0..{NUM_PROFILES})");
        self.xfer_expect(&[CMD_RESET_PROFILE, profile], &format!("reset_profile({profile})"))?;
        Ok(())
    }

    pub fn duplicate_profile(&self, dst: u8, src: u8) -> Result<()> {
        ensure!((dst as usize) < NUM_PROFILES && (src as usize) < NUM_PROFILES, "profile index out of range");
        self.xfer_expect(&[CMD_DUPLICATE_PROFILE, dst, src], &format!("duplicate_profile({dst} <- {src})"))?;
        Ok(())
    }

    pub fn get_keymap(&self, profile: u8, layer: u8) -> Result<[u8; NUM_KEYS]> {
        let rep = self.xfer_expect(&[CMD_GET_KEYMAP, profile, layer, 0, 0], &format!("get_keymap(p={profile}, l={layer})"))?;
        let mut out = [0u8; NUM_KEYS];
        out.copy_from_slice(&rep[1..1 + NUM_KEYS]);
        Ok(out)
    }

    pub fn set_keymap(&self, profile: u8, layer: u8, keys: &[u8; NUM_KEYS]) -> Result<()> {
        self.set_keymap_checked(profile, layer, None, keys)
    }

    /// Write a keymap layer while allowing any pre-existing `SP_BOOT (0xD4)` binding
    /// (such as firmware's default Fn Layer 1 `\` key) to remain untouched, while still
    /// refusing to newly bind `0xD4` onto any key.
    pub fn set_keymap_preserving(&self, profile: u8, layer: u8, prev: &[u8; NUM_KEYS], keys: &[u8; NUM_KEYS]) -> Result<()> {
        self.set_keymap_checked(profile, layer, Some(prev), keys)
    }

    fn set_keymap_range(&self, profile: u8, layer: u8, offset: usize, slice: &[u8]) -> Result<()> {
        ensure!(
            !slice.is_empty()
                && slice.len() <= 59
                && offset.checked_add(slice.len()).is_some_and(|end| end <= NUM_KEYS),
            "set_keymap_range(off={offset}, len={}) out of range",
            slice.len()
        );
        let mut req = [0u8; 64];
        req[..5].copy_from_slice(&[CMD_SET_KEYMAP, profile, layer, offset as u8, slice.len() as u8]);
        req[5..5 + slice.len()].copy_from_slice(slice);
        self.xfer_expect(&req[..5 + slice.len()], &format!("set_keymap(p={profile}, l={layer}, off={offset})"))?;
        Ok(())
    }

    fn set_keymap_checked(&self, profile: u8, layer: u8, prev: Option<&[u8; NUM_KEYS]>, keys: &[u8; NUM_KEYS]) -> Result<()> {
        validate_keymap_sp_boot(prev, keys)?;
        for &(offset, len) in &[(0usize, 59usize), (59, 2)] {
            self.set_keymap_range(profile, layer, offset, &keys[offset..offset + len])?;
        }
        Ok(())
    }

    pub fn get_actuation_map(&self, profile: u8) -> Result<[Actuation; NUM_KEYS]> {
        let mut out = [Actuation::default(); NUM_KEYS];
        for &(offset, count) in &[(0usize, 15usize), (15, 15), (30, 15), (45, 15), (60, 1)] {
            let rep = self.xfer_expect(&[CMD_GET_ACTUATION_MAP, profile, offset as u8, 0], &format!("get_actuation_map(p={profile}, off={offset})"))?;
            for i in 0..count {
                out[offset + i] = Actuation::from_wire(&rep[1 + i * 4..5 + i * 4])?;
            }
        }
        Ok(out)
    }

    pub fn set_actuation_range(&self, profile: u8, offset: usize, slice: &[Actuation]) -> Result<()> {
        ensure!(
            !slice.is_empty()
                && slice.len() <= 15
                && offset.checked_add(slice.len()).is_some_and(|end| end <= NUM_KEYS),
            "set_actuation_range(off={offset}, len={}) out of range",
            slice.len()
        );
        let mut req = [0u8; 64];
        req[..4].copy_from_slice(&[CMD_SET_ACTUATION_MAP, profile, offset as u8, slice.len() as u8]);
        for (i, act) in slice.iter().enumerate() {
            req[4 + i * 4..8 + i * 4].copy_from_slice(&act.to_wire());
        }
        self.xfer_expect(&req[..4 + slice.len() * 4], &format!("set_actuation_map(p={profile}, off={offset})"))?;
        Ok(())
    }

    pub fn set_actuation_map(&self, profile: u8, map: &[Actuation; NUM_KEYS]) -> Result<()> {
        for &(offset, count) in &[(0usize, 15usize), (15, 15), (30, 15), (45, 15), (60, 1)] {
            self.set_actuation_range(profile, offset, &map[offset..offset + count])?;
        }
        Ok(())
    }

    /// Read v2.15+ high-resolution `ACT2` actuation/RT map (`0xF1`).
    /// Returns `Ok(None)` cleanly on `<= v2.14` firmware (`CMD_UNKNOWN` = `0xFF`).
    pub fn get_actuation_hd_map(&self, profile: u8) -> Result<Option<[ActuationHd; NUM_KEYS]>> {
        self.get_actuation_hd_map_resolved(profile, None, None)
    }

    /// Read v2.15+ `ACT2` map (`0xF1`), resolving any uninitialized (`valid == 0`) slots from legacy `actuation`.
    pub fn get_actuation_hd_map_resolved(
        &self,
        profile: u8,
        legacy: Option<&[Actuation; NUM_KEYS]>,
        switch_types: Option<&[u8; NUM_KEYS]>,
    ) -> Result<Option<[ActuationHd; NUM_KEYS]>> {
        ensure!(
            (profile as usize) < NUM_PROFILES,
            "profile {profile} out of range (0..{NUM_PROFILES})"
        );
        let mut out = [ActuationHd::default(); NUM_KEYS];
        for (chunk_idx, &(offset, count)) in
            [(0usize, 15usize), (15, 15), (30, 15), (45, 15), (60, 1)].iter().enumerate()
        {
            let rep = if chunk_idx == 0 {
                let Some(r) = self.xfer_opt(
                    &[CMD_GET_ACTUATION_HD, profile, offset as u8],
                    1500,
                    &format!("get_actuation_hd(p={profile}, off={offset})"),
                )? else {
                    return Ok(None);
                };
                r
            } else {
                self.xfer_expect(
                    &[CMD_GET_ACTUATION_HD, profile, offset as u8],
                    &format!("get_actuation_hd(p={profile}, off={offset})"),
                )?
            };
            let decoded = decode_actuation_hd_chunk(&rep, count)?;
            for (i, (hd, valid)) in decoded.into_iter().enumerate() {
                let k = offset + i;
                out[k] = if valid {
                    hd
                } else if let Some(leg) = legacy {
                    let travel = switch_types
                        .and_then(|sw| crate::switches::get(sw[k]))
                        .map_or(3.5, |s| s.travel_max);
                    ActuationHd::from_legacy(leg[k], travel)
                } else {
                    ActuationHd::default()
                };
            }
        }
        Ok(Some(out))
    }

    /// Write a contiguous range (1..=15 keys) of v2.15+ `ACT2` high-resolution settings (`0xF2`).
    pub fn set_actuation_hd_range(&self, profile: u8, offset: usize, slice: &[ActuationHd]) -> Result<()> {
        let req = encode_actuation_hd_range(profile, offset, slice)?;
        self.xfer_expect(&req, &format!("set_actuation_hd(p={profile}, off={offset})"))?;
        Ok(())
    }

    /// Write all 61 keys of v2.15+ `ACT2` high-resolution settings (`0xF2`).
    pub fn set_actuation_hd_map(&self, profile: u8, map: &[ActuationHd; NUM_KEYS]) -> Result<()> {
        for &(offset, count) in &[(0usize, 15usize), (15, 15), (30, 15), (45, 15), (60, 1)] {
            self.set_actuation_hd_range(profile, offset, &map[offset..offset + count])?;
        }
        Ok(())
    }

    pub fn get_advanced_keys(&self, profile: u8) -> Result<[AdvancedKey; NUM_ADVANCED_KEYS]> {
        let raw = self.read_chunked_bytes::<{ NUM_ADVANCED_KEYS * ADV_KEY_WIRE_LEN }>(CMD_GET_ADVANCED_KEYS, profile, "get_advanced_keys")?;
        let mut out = [AdvancedKey::default(); NUM_ADVANCED_KEYS];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = AdvancedKey::from_wire(&raw[i * ADV_KEY_WIRE_LEN..(i + 1) * ADV_KEY_WIRE_LEN])?;
        }
        Ok(out)
    }

    pub fn set_advanced_keys_range(&self, profile: u8, start_slot: usize, slots: &[AdvancedKey]) -> Result<()> {
        ensure!(
            !slots.is_empty()
                && slots.len() <= 4
                && start_slot.checked_add(slots.len()).is_some_and(|end| end <= NUM_ADVANCED_KEYS),
            "set_advanced_keys_range(slot={start_slot}, len={}) out of range",
            slots.len()
        );
        let mut payload = [0u8; 4 * ADV_KEY_WIRE_LEN];
        for (i, ak) in slots.iter().enumerate() {
            validate_advanced_key_sp_boot(ak)?;
            payload[i * ADV_KEY_WIRE_LEN..(i + 1) * ADV_KEY_WIRE_LEN].copy_from_slice(&ak.to_wire());
        }
        self.write_chunked_u16(
            CMD_SET_ADVANCED_KEYS, profile, (start_slot * ADV_KEY_WIRE_LEN) as u16,
            &payload[..slots.len() * ADV_KEY_WIRE_LEN], &format!("set_advanced_keys_range(p={profile}, slot={start_slot})"),
        )
    }

    pub fn set_advanced_key(&self, profile: u8, slot: u8, ak: &AdvancedKey) -> Result<()> {
        ensure!((slot as usize) < NUM_ADVANCED_KEYS, "advanced key slot {slot} out of range (0..{NUM_ADVANCED_KEYS})");
        self.set_advanced_keys_range(profile, slot as usize, std::slice::from_ref(ak))
    }

    pub fn get_macros(&self, profile: u8) -> Result<[MacroNode; NUM_MACRO_NODES]> {
        let raw = self.read_chunked_bytes::<{ NUM_MACRO_NODES * MACRO_NODE_WIRE_LEN }>(CMD_GET_MACROS, profile, "get_macros")?;
        let mut out = [MacroNode::default(); NUM_MACRO_NODES];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = MacroNode::from_wire(&raw[i * MACRO_NODE_WIRE_LEN..(i + 1) * MACRO_NODE_WIRE_LEN])?;
        }
        Ok(out)
    }

    pub fn set_macros_range(&self, profile: u8, start_node: usize, nodes: &[MacroNode]) -> Result<()> {
        ensure!(
            !nodes.is_empty()
                && nodes.len() <= 14
                && start_node.checked_add(nodes.len()).is_some_and(|end| end <= NUM_MACRO_NODES),
            "set_macros_range(node={start_node}, len={}) out of range",
            nodes.len()
        );
        let mut payload = [0u8; 14 * MACRO_NODE_WIRE_LEN];
        for (i, n) in nodes.iter().enumerate() {
            validate_macro_node_sp_boot(n)?;
            payload[i * MACRO_NODE_WIRE_LEN..(i + 1) * MACRO_NODE_WIRE_LEN].copy_from_slice(&n.to_wire());
        }
        let off = (start_node * MACRO_NODE_WIRE_LEN) as u16;
        self.write_chunked_u16(CMD_SET_MACROS, profile, off, &payload[..nodes.len() * MACRO_NODE_WIRE_LEN], &format!("set_macros(p={profile}, off={off})"))
    }

    pub fn set_macros(&self, profile: u8, nodes: &[MacroNode; NUM_MACRO_NODES]) -> Result<()> {
        // 14 macro nodes = 56 bytes per packet (aligned to item_size = 4, <= 59)
        for (chunk_idx, chunk) in nodes.chunks(14).enumerate() {
            self.set_macros_range(profile, chunk_idx * 14, chunk)?;
        }
        Ok(())
    }

    pub fn get_gamepad_buttons(&self, profile: u8) -> Result<[u8; NUM_KEYS]> {
        let rep = self.xfer_expect(&[CMD_GET_GAMEPAD_BUTTONS, profile, 0, 0], &format!("get_gamepad_buttons(p={profile})"))?;
        let mut out = [0u8; NUM_KEYS];
        out.copy_from_slice(&rep[1..1 + NUM_KEYS]);
        Ok(out)
    }

    pub fn set_gamepad_buttons_range(&self, profile: u8, offset: usize, slice: &[u8]) -> Result<()> {
        ensure!(
            !slice.is_empty()
                && slice.len() <= 60
                && offset.checked_add(slice.len()).is_some_and(|end| end <= NUM_KEYS),
            "set_gamepad_buttons_range(off={offset}, len={}) out of range",
            slice.len()
        );
        let mut req = [0u8; 64];
        req[..4].copy_from_slice(&[CMD_SET_GAMEPAD_BUTTONS, profile, offset as u8, slice.len() as u8]);
        req[4..4 + slice.len()].copy_from_slice(slice);
        self.xfer_expect(&req[..4 + slice.len()], &format!("set_gamepad_buttons(p={profile}, off={offset})"))?;
        Ok(())
    }

    pub fn set_gamepad_buttons(&self, profile: u8, btns: &[u8; NUM_KEYS]) -> Result<()> {
        for &(offset, len) in &[(0usize, 60usize), (60, 1)] {
            self.set_gamepad_buttons_range(profile, offset, &btns[offset..offset + len])?;
        }
        Ok(())
    }

    pub fn get_gamepad_options(&self, profile: u8) -> Result<GamepadOptions> {
        let rep = self.xfer_expect(&[CMD_GET_GAMEPAD_OPTIONS, profile], &format!("get_gamepad_options(p={profile})"))?;
        GamepadOptions::from_wire(&rep[1..10])
    }

    pub fn set_gamepad_options(&self, profile: u8, opts: &GamepadOptions) -> Result<()> {
        let mut req = [0u8; 11];
        req[0] = CMD_SET_GAMEPAD_OPTIONS;
        req[1] = profile;
        req[2..11].copy_from_slice(&opts.to_wire());
        self.xfer_expect(&req, &format!("set_gamepad_options(p={profile})"))?;
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    fn read_rgb_bundle(&self) -> Result<(Option<RgbGlobalState>, [RgbLayer; RGB_MAX_LAYERS], [RgbColor; RGB_LED_COUNT], Option<RgbIndicators>)> {
        let rgb = self.rgb_get_state_opt().context("reading RGB global state")?;
        let mut layers = [RgbLayer::default(); RGB_MAX_LAYERS];
        let mut per_key = [RgbColor::default(); RGB_LED_COUNT];
        let mut indicators = None;
        if rgb.is_some() {
            for (i, slot) in layers.iter_mut().enumerate() {
                *slot = self.rgb_get_layer(i as u8).with_context(|| format!("reading RGB layer {i}"))?;
            }
            per_key = self.rgb_get_per_key().context("reading RGB per-key colors")?;
            indicators = self.rgb_get_indicators().context("reading RGB indicators")?;
        }
        Ok((rgb, layers, per_key, indicators))
    }

    #[allow(clippy::too_many_arguments)]
    fn write_rgb_diff(
        &self,
        cur_rgb: Option<RgbGlobalState>,
        cur_layers: &[RgbLayer; RGB_MAX_LAYERS],
        cur_per_key: &[RgbColor; RGB_LED_COUNT],
        cur_ind: Option<RgbIndicators>,
        target_rgb: Option<RgbGlobalState>,
        target_layers: &[RgbLayer],
        target_per_key: &[RgbColor],
        target_ind: Option<RgbIndicators>,
        verb: &str,
    ) -> Result<bool> {
        let mut wrote = false;
        if let Some(rgb_st) = target_rgb {
            let mut wrote_core = false;
            for (start, len) in changed_ranges(cur_per_key, target_per_key, 20) {
                self.rgb_set_per_key_range(start, &target_per_key[start..start + len])
                    .with_context(|| format!("{verb} RGB per-key colors"))?;
                wrote_core = true;
            }
            for i in 0..RGB_MAX_LAYERS {
                if target_layers[i] != cur_layers[i] {
                    self.rgb_set_layer(i as u8, &target_layers[i])
                        .with_context(|| format!("{verb} RGB layer {i}"))?;
                    wrote_core = true;
                }
            }
            // Write global RGB state last so preset_id / base_mode aren't clobbered by layer/per-key writes.
            if cur_rgb != Some(rgb_st) || wrote_core {
                self.rgb_set_state(&rgb_st).with_context(|| format!("{verb} RGB global state"))?;
                wrote_core = true;
            }
            wrote |= wrote_core;
        }
        if target_ind != cur_ind
            && let Some(ind) = target_ind
        {
            self.rgb_set_indicators(&ind).with_context(|| format!("{verb} RGB indicators"))?;
            wrote = true;
        }
        Ok(wrote)
    }

    fn read_profile_arrays(
        &self,
        profile: u8,
        switch_types: Option<&[u8; NUM_KEYS]>,
        ctx: &str,
    ) -> Result<ProfileArrays> {
        let mut keymaps = [[0u8; NUM_KEYS]; NUM_LAYERS];
        for (l, slot) in keymaps.iter_mut().enumerate() {
            *slot = self.get_keymap(profile, l as u8).with_context(|| format!("{ctx}keymap layer {l}"))?;
        }
        let actuation = self.get_actuation_map(profile).with_context(|| format!("{ctx}actuation"))?;
        let actuation_hd = self
            .get_actuation_hd_map_resolved(profile, Some(&actuation), switch_types)
            .with_context(|| format!("{ctx}HD actuation"))?;
        Ok(ProfileArrays {
            keymaps,
            actuation,
            actuation_hd,
            advanced_keys: self.get_advanced_keys(profile).with_context(|| format!("{ctx}advanced keys"))?,
            macros: self.get_macros(profile).with_context(|| format!("{ctx}macros"))?,
            gamepad_buttons: self.get_gamepad_buttons(profile).with_context(|| format!("{ctx}gamepad buttons"))?,
            gamepad_options: self.get_gamepad_options(profile).with_context(|| format!("{ctx}gamepad options"))?,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn write_profile_diff(
        &self,
        profile: u8,
        cur: &ProfileArrays,
        dst_act: &[Actuation],
        dst_act_hd: Option<&[ActuationHd]>,
        dst_km: &[&[u8]],
        dst_adv: &[AdvancedKey],
        dst_mac: &[MacroNode],
        dst_gp: &[u8],
        dst_gp_opt: &GamepadOptions,
        ctx: &str,
    ) -> Result<Vec<&'static str>> {
        let mut written = Vec::new();
        if let (Some(cur_hd), Some(target_hd)) = (&cur.actuation_hd, dst_act_hd) {
            let hd_ranges = changed_ranges(cur_hd, target_hd, ACT2_KEYS_PER_PACKET);
            if !hd_ranges.is_empty() {
                for (s, len) in hd_ranges {
                    self.set_actuation_hd_range(profile, s, &target_hd[s..s + len])
                        .with_context(|| format!("{ctx}HD actuation"))?;
                }
                written.push("Actuation");
            }
        } else {
            let act_ranges = changed_ranges(&cur.actuation, dst_act, 15);
            if !act_ranges.is_empty() {
                for (s, len) in act_ranges {
                    self.set_actuation_range(profile, s, &dst_act[s..s + len])
                        .with_context(|| format!("{ctx}actuation"))?;
                }
                written.push("Actuation");
            }
        }
        let mut wrote_km = false;
        for (l, target_layer) in dst_km.iter().enumerate() {
            let km_ranges = changed_ranges(&cur.keymaps[l], target_layer, 59);
            if !km_ranges.is_empty() {
                let target_arr: [u8; NUM_KEYS] = (*target_layer).try_into().expect("validated keymap length");
                validate_keymap_sp_boot(Some(&cur.keymaps[l]), &target_arr)?;
                for (s, len) in km_ranges {
                    self.set_keymap_range(profile, l as u8, s, &target_arr[s..s + len]).with_context(|| format!("{ctx}keymap layer {l}"))?;
                }
                wrote_km = true;
            }
        }
        if wrote_km { written.push("Keymap"); }
        let mac_ranges = changed_ranges(&cur.macros, dst_mac, 14);
        if !mac_ranges.is_empty() {
            for (s, len) in mac_ranges {
                self.set_macros_range(profile, s, &dst_mac[s..s + len]).with_context(|| format!("{ctx}macros"))?;
            }
            written.push("Macros");
        }
        let adv_ranges = changed_ranges(&cur.advanced_keys, dst_adv, 4);
        if !adv_ranges.is_empty() {
            for (s, len) in adv_ranges {
                self.set_advanced_keys_range(profile, s, &dst_adv[s..s + len]).with_context(|| format!("{ctx}advanced keys"))?;
            }
            written.push("Advanced keys");
        }
        let mut wrote_gp = false;
        for (s, len) in changed_ranges(&cur.gamepad_buttons, dst_gp, 60) {
            self.set_gamepad_buttons_range(profile, s, &dst_gp[s..s + len]).with_context(|| format!("{ctx}gamepad buttons"))?;
            wrote_gp = true;
        }
        if *dst_gp_opt != cur.gamepad_options {
            self.set_gamepad_options(profile, dst_gp_opt).with_context(|| format!("{ctx}gamepad options"))?;
            wrote_gp = true;
        }
        if wrote_gp { written.push("Gamepad"); }
        Ok(written)
    }

    pub fn read_status(&self) -> Result<LibhmkStatus> {
        let version = self.firmware_version()?;
        let profile = self.get_profile()?;
        let options = self.get_options()?;
        let switch_types = self.get_switch_types().context("reading onboard switch types")?;
        let p = self.read_profile_arrays(profile, switch_types.as_ref(), "reading ")?;
        // RGB extension (0xE0..0xE6) is optional for older Stage 2 builds without RGB support,
        // but once CMD_RGB_GET_STATE succeeds, layer/per-key read errors must propagate so a
        // transient HID glitch never overwrites real RGB settings with all-black defaults.
        let (rgb, layers, per_key, indicators) = self.read_rgb_bundle()?;
        let key_cal = self.get_key_calibration().context("reading per-key calibration")?;
        let health = self.get_health().context("reading board health")?;
        let perf_config = self.get_perf_config().context("reading performance config")?;
        Ok(LibhmkStatus {
            version, profile, options,
            keymaps: p.keymaps, actuation: p.actuation, actuation_hd: p.actuation_hd,
            advanced_keys: p.advanced_keys,
            macros: p.macros, gamepad_buttons: p.gamepad_buttons, gamepad_options: p.gamepad_options,
            rgb, layers, per_key, indicators, key_cal, switch_types,
            health, perf_config, measured_scan_hz: None,
        })
    }

    /// Write ONLY the sections and contiguous changed ranges between `stored` and `draft`.
    pub fn apply_diff(&self, stored: &LibhmkStatus, draft: &LibhmkStatus) -> Result<Vec<&'static str>> {
        let mut written = Vec::new();
        if draft.options != stored.options {
            self.set_options(draft.options).context("writing USB options")?;
            written.push("USB options");
        }
        let cur = ProfileArrays {
            keymaps: stored.keymaps,
            actuation: stored.actuation,
            actuation_hd: stored.actuation_hd,
            advanced_keys: stored.advanced_keys,
            macros: stored.macros,
            gamepad_buttons: stored.gamepad_buttons,
            gamepad_options: stored.gamepad_options,
        };
        let km_refs: [&[u8]; NUM_LAYERS] = std::array::from_fn(|l| draft.keymaps[l].as_slice());
        written.extend(self.write_profile_diff(
            draft.profile, &cur, &draft.actuation, draft.actuation_hd.as_ref().map(|a| a.as_slice()),
            &km_refs, &draft.advanced_keys,
            &draft.macros, &draft.gamepad_buttons, &draft.gamepad_options, "writing ",
        )?);
        if self.write_rgb_diff(
            stored.rgb, &stored.layers, &stored.per_key, stored.indicators,
            draft.rgb, &draft.layers, &draft.per_key, draft.indicators, "writing",
        )? {
            written.push("Lighting");
        }
        if draft.perf_config != stored.perf_config
            && let Some(pc) = draft.perf_config
        {
            self.set_perf_config(&pc).context("writing performance config")?;
            written.push("Performance tuning");
        }
        Ok(written)
    }

    /// Read a complete 4-profile backup snapshot from the custom `libhmk` keyboard.
    /// Reads every profile directly by index (`0..NUM_PROFILES`) without calling `set_profile`.
    pub fn read_full_backup(&mut self, switch_types: Option<[u8; NUM_KEYS]>, created_at: String) -> Result<LibhmkBackup> {
        let firmware_version = self.firmware_version().context("reading firmware version")?;
        let active_profile = self.get_profile().context("reading active profile")?;
        ensure!((active_profile as usize) < NUM_PROFILES, "keyboard reported invalid active profile {active_profile}");
        let options = self.get_options().context("reading USB options")?;
        let (rgb, layers_arr, per_key_arr, rgb_indicators) = self.read_rgb_bundle()?;
        let (rgb_layers, rgb_per_key) = if rgb.is_some() { (layers_arr.to_vec(), per_key_arr.to_vec()) } else { (Vec::new(), Vec::new()) };
        let hw_switch_types = self.get_switch_types().ok().flatten();
        let eff_switch_types = hw_switch_types.or(switch_types);
        let perf_config = self.get_perf_config().ok().flatten();

        let mut profiles = Vec::with_capacity(NUM_PROFILES);
        for p in 0..NUM_PROFILES {
            let pa = self.read_profile_arrays(p as u8, eff_switch_types.as_ref(), &format!("reading profile {} ", p + 1))?;
            profiles.push(LibhmkProfileBackup {
                actuation: pa.actuation.to_vec(),
                actuation_hd: pa.actuation_hd.map(|a| a.to_vec()),
                keymaps: pa.keymaps.iter().map(|k| k.to_vec()).collect(),
                advanced_keys: pa.advanced_keys.to_vec(),
                gamepad_buttons: pa.gamepad_buttons.to_vec(),
                gamepad_options: pa.gamepad_options,
                macros: Some(pa.macros.to_vec()),
            });
        }
        let macros = profiles[active_profile as usize].macros.clone().unwrap_or_else(|| vec![MacroNode::default(); NUM_MACRO_NODES]);
        Ok(LibhmkBackup {
            format_version: LIBHMK_BACKUP_FORMAT_VERSION,
            kind: LIBHMK_BACKUP_KIND.to_string(),
            created_at, firmware_version, active_profile, options, macros, profiles,
            rgb, rgb_layers, rgb_per_key, rgb_indicators,
            switch_types: eff_switch_types.map(|s| s.to_vec()),
            perf_config,
        })
    }

    /// Validate and restore a full 4-profile backup to the custom `libhmk` keyboard.
    /// Validates everything (including `SP_BOOT` preservation across all 4x4 keymaps)
    /// BEFORE writing a single byte, then diff-writes only changed ranges.
    pub fn restore_full_backup(&mut self, backup: &LibhmkBackup) -> Result<()> {
        backup.validate().context("validating backup file")?;
        let cur_profile = self.get_profile().context("reading current active profile")?;
        let cur_options = self.get_options().context("reading current USB options")?;
        let cur_sw = self.get_switch_types().context("reading current onboard switch types")?;

        let mut cur_profiles = Vec::with_capacity(NUM_PROFILES);
        let mut cur_keymaps = [[[0u8; NUM_KEYS]; NUM_LAYERS]; NUM_PROFILES];
        for (p, km_slot) in cur_keymaps.iter_mut().enumerate() {
            let pa = self.read_profile_arrays(p as u8, cur_sw.as_ref(), &format!("reading current profile {} ", p + 1))?;
            *km_slot = pa.keymaps;
            cur_profiles.push(pa);
        }

        // Reject any newly injected SP_BOOT (0xD4) in any keymap before writing anything.
        backup.validate_keymaps_against(&cur_keymaps).context("validating backup keymaps against keyboard")?;

        let (cur_rgb_opt, cur_rgb_layers, cur_rgb_per_key, cur_ind_opt) = if backup.rgb.is_some() {
            self.read_rgb_bundle()?
        } else {
            let cur_ind = if backup.rgb_indicators.is_some() {
                self.rgb_get_indicators().context("reading current RGB indicators")?
            } else {
                None
            };
            (None, [RgbLayer::default(); RGB_MAX_LAYERS], [RgbColor::default(); RGB_LED_COUNT], cur_ind)
        };

        // --- All validation passed; now apply ONLY changed fields/ranges ---
        if backup.options != cur_options {
            self.set_options(backup.options).context("restoring USB options")?;
        }
        for (p, prof) in backup.profiles.iter().enumerate() {
            let km_refs: Vec<&[u8]> = prof.keymaps.iter().map(Vec::as_slice).collect();
            let target_macros = prof.macros.as_deref().unwrap_or(&backup.macros);
            self.write_profile_diff(
                p as u8, &cur_profiles[p], &prof.actuation, prof.actuation_hd.as_deref(),
                &km_refs, &prof.advanced_keys,
                target_macros, &prof.gamepad_buttons, &prof.gamepad_options, &format!("restoring profile {} ", p + 1),
            )?;
        }
        // Only write RGB / indicators if the connected firmware supports them.
        self.write_rgb_diff(
            cur_rgb_opt, &cur_rgb_layers, &cur_rgb_per_key, cur_ind_opt,
            cur_rgb_opt.and(backup.rgb), &backup.rgb_layers, &backup.rgb_per_key, cur_ind_opt.and(backup.rgb_indicators), "restoring",
        )?;
        if let Some(sw) = &backup.switch_types
            && sw.len() == NUM_KEYS
            && let Some(cur_sw_arr) = cur_sw
        {
            let target_sw: [u8; NUM_KEYS] = std::array::from_fn(|i| sanitize_switch_type(sw[i]));
            if target_sw != cur_sw_arr {
                self.set_switch_types(&target_sw).context("restoring onboard switch types")?;
            }
        }
        if let Some(mut target_pc) = backup.perf_config
            && let Some(cur_pc) = self.get_perf_config().context("reading current performance config")?
        {
            // Keep pre-v2.15 boards happy if restoring a v2.15 backup with tournament_safe enabled.
            if target_pc.tournament_safe && cur_profiles[0].actuation_hd.is_none() {
                target_pc.tournament_safe = false;
            }
            if target_pc != cur_pc {
                self.set_perf_config(&target_pc).context("restoring performance config")?;
            }
        }
        if cur_profile != backup.active_profile {
            self.set_profile(backup.active_profile).context("restoring active profile")?;
        }
        Ok(())
    }
}

struct ProfileArrays {
    keymaps: [[u8; NUM_KEYS]; NUM_LAYERS],
    actuation: [Actuation; NUM_KEYS],
    actuation_hd: Option<[ActuationHd; NUM_KEYS]>,
    advanced_keys: [AdvancedKey; NUM_ADVANCED_KEYS],
    macros: [MacroNode; NUM_MACRO_NODES],
    gamepad_buttons: [u8; NUM_KEYS],
    gamepad_options: GamepadOptions,
}

/// Split differences between `old` and `new` into contiguous `(start, len)` ranges,
/// each at most `max_chunk` items long so unchanged items never trigger flash writes.
pub fn changed_ranges<T: PartialEq>(old: &[T], new: &[T], max_chunk: usize) -> Vec<(usize, usize)> {
    let n = old.len().min(new.len());
    let max_c = max_chunk.max(1);
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if old[i] == new[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && old[i] != new[i] && (i - start) < max_c {
            i += 1;
        }
        out.push((start, i - start));
    }
    out
}

pub fn validate_keymap_sp_boot(prev: Option<&[u8; NUM_KEYS]>, keys: &[u8; NUM_KEYS]) -> Result<()> {
    for (i, &kc) in keys.iter().enumerate() {
        if kc == 0xD4 && prev.is_none_or(|p| p[i] != 0xD4) {
            bail!("refused to bind SP_BOOT (0xD4) to key {i}");
        }
    }
    Ok(())
}

pub fn validate_advanced_key_sp_boot(ak: &AdvancedKey) -> Result<()> {
    match ak.data {
        AdvancedKeyData::Dks { keycodes, .. } => {
            if keycodes.contains(&0xD4) {
                bail!("refused to bind SP_BOOT (0xD4) in DKS advanced key");
            }
        }
        AdvancedKeyData::TapHold { tap_keycode, hold_keycode, .. } => {
            if tap_keycode == 0xD4 || hold_keycode == 0xD4 {
                bail!("refused to bind SP_BOOT (0xD4) in Tap-Hold advanced key");
            }
        }
        AdvancedKeyData::Toggle { keycode, .. } => {
            if keycode == 0xD4 {
                bail!("refused to bind SP_BOOT (0xD4) in Toggle advanced key");
            }
        }
        AdvancedKeyData::None | AdvancedKeyData::NullBind { .. } | AdvancedKeyData::Macro { .. } => {}
    }
    Ok(())
}

pub fn validate_macro_node_sp_boot(node: &MacroNode) -> Result<()> {
    if node.keycode == 0xD4 {
        bail!("refused to bind SP_BOOT (0xD4) in macro node");
    }
    Ok(())
}

pub fn build_reset_key_cal_packet(keys: &[u8]) -> Result<Vec<u8>> {
    if keys.is_empty() || keys.len() > NUM_KEYS {
        bail!("reset_key_calibration count {} out of range (1..={NUM_KEYS})", keys.len());
    }
    if let Some(&bad) = keys.iter().find(|&&k| k as usize >= NUM_KEYS) {
        bail!("reset_key_calibration key index {bad} out of range (0..{NUM_KEYS})");
    }
    let mut req = Vec::with_capacity(2 + keys.len());
    req.push(CMD_RESET_KEY_CALIBRATION);
    req.push(keys.len() as u8);
    req.extend_from_slice(keys);
    Ok(req)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_global_state_wire_roundtrip() {
        let st = RgbGlobalState {
            brightness: 170,
            brightness_unlock: true,
            tachyon_mode: true,
            preset_id: 6,
            base_mode: 2,
            base_dir: 3,
            base_color_a: RgbColor { r: 1, g: 2, b: 3 },
            base_color_b: RgbColor { r: 250, g: 200, b: 100 },
        };
        let wire = st.to_wire();
        assert_eq!(RgbGlobalState::from_wire(&wire).unwrap(), st);
    }

    #[test]
    fn rgb_layer_wire_roundtrip() {
        let l = RgbLayer {
            fx_type: 6,
            blend: 1,
            dir: 4,
            speed: 120,
            width: 48,
            opacity: 255,
            color_a: RgbColor { r: 0, g: 255, b: 204 },
            color_b: RgbColor { r: 255, g: 208, b: 0 },
        };
        let wire = l.to_wire();
        assert_eq!(RgbLayer::from_wire(&wire).unwrap(), l);
    }

    #[test]
    fn rgb_presets_cover_all_eight_custom_slots() {
        assert_eq!(RGB_PRESETS.len(), 8);
        for (idx, &(pid, name, desc)) in RGB_PRESETS.iter().enumerate() {
            assert_eq!(pid as usize, idx);
            assert!(!name.is_empty());
            assert!(!desc.is_empty());
        }
    }

    #[test]
    fn rgb_color_u32_roundtrip_and_per_key_chunks() {
        let c = RgbColor::from_u32(0xFF_C4_00);
        assert_eq!(c, RgbColor::new(0xFF, 0xC4, 0x00));
        assert_eq!(c.to_u32(), 0xFF_C4_00);
        let chunks = [(0usize, 20usize), (20, 20), (40, 20), (60, 1)];
        assert_eq!(chunks.iter().map(|&(_, n)| n).sum::<usize>(), RGB_LED_COUNT);
        for &(_, n) in &chunks {
            assert!(3 + n * 3 <= 64);
        }
    }

    #[test]
    fn actuation_and_mm_roundtrip() {
        let a = Actuation { actuation_point: mm_to_dist(0.40), rt_down: mm_to_dist(0.15), rt_up: mm_to_dist(0.20), continuous: true };
        assert_eq!(Actuation::from_wire(&a.to_wire()).unwrap(), a);
        assert!((dist_to_mm(mm_to_dist(2.0)) - 2.0).abs() < 0.03);
        assert_eq!(mm_to_dist(0.0), 0);
        assert_eq!(mm_to_dist(4.0), 255);
    }

    #[test]
    fn advanced_key_all_variants_wire_roundtrip() {
        let cases = [
            AdvancedKey { layer: 0, key: 29, data: AdvancedKeyData::NullBind { secondary_key: 31, behavior: 4, bottom_out_point: 220 } },
            AdvancedKey {
                layer: 0,
                key: 16,
                data: AdvancedKeyData::Dks {
                    keycodes: [0x18, 0x7C, 0x00, 0x00],
                    bitmap: [0b10_00_00_01, 0b00_10_01_00, 0, 0],
                    bottom_out_point: 210,
                },
            },
            AdvancedKey {
                layer: 1,
                key: 28,
                data: AdvancedKeyData::TapHold { tap_keycode: 0x27, hold_keycode: 0x7B, tapping_term: 185, hold_on_other_key_press: true },
            },
            AdvancedKey { layer: 0, key: 41, data: AdvancedKeyData::Toggle { keycode: 0x7C, tapping_term: 200 } },
            AdvancedKey { layer: 0, key: 5, data: AdvancedKeyData::Macro { head: 3 } },
            AdvancedKey::default(),
        ];
        for ak in cases {
            let wire = ak.to_wire();
            assert_eq!(wire.len(), ADV_KEY_WIRE_LEN);
            assert_eq!(AdvancedKey::from_wire(&wire).unwrap(), ak);
        }
    }

    #[test]
    fn macro_node_and_gamepad_options_wire_roundtrip() {
        let n = MacroNode { keycode: 0x02, action: 2, delay: 450, next: 7 };
        assert_eq!(MacroNode::from_wire(&n.to_wire()).unwrap(), n);
        let n_end = MacroNode { keycode: 0x26, action: 3, delay: 8191, next: MACRO_NODE_NONE };
        assert_eq!(MacroNode::from_wire(&n_end.to_wire()).unwrap(), n_end);

        let gp = GamepadOptions {
            analog_curve: [[15, 0], [80, 70], [180, 195], [240, 255]],
            keyboard_enabled: false,
            gamepad_override: true,
            square_joystick: true,
            snappy_joystick: true,
        };
        assert_eq!(GamepadOptions::from_wire(&gp.to_wire()).unwrap(), gp);
    }

    #[test]
    fn keycode_table_never_exposes_sp_boot() {
        for &(_, group) in KEYCODE_GROUPS {
            for &(code, name) in group {
                assert_ne!(code, 0xD4, "SP_BOOT must stay blocked from user key picker");
                assert_eq!(kc_name(code), name);
            }
        }
    }

    #[test]
    fn keymap_sp_boot_validation_preserves_existing_but_blocks_new() {
        let mut prev = [0x01u8; NUM_KEYS];
        prev[27] = 0xD4; // default Fn Layer 1 '\'
        let mut next = prev;
        next[16] = 0x50; // remap W -> Up on Fn Layer 1
        assert!(validate_keymap_sp_boot(Some(&prev), &next).is_ok());
        assert!(validate_keymap_sp_boot(None, &next).is_err());

        // Attempting to bind SP_BOOT to a new key is still rejected
        let mut bad = next;
        bad[10] = 0xD4;
        assert!(validate_keymap_sp_boot(Some(&prev), &bad).is_err());
    }

    #[test]
    fn options_preserves_unknown_reserved_bits() {
        let opts = LibhmkOptions::from_raw(0b0000_1010_0000_0111);
        assert!(opts.xinput_enabled);
        assert!(opts.high_polling_rate_enabled);
        let mut modified = opts;
        modified.xinput_enabled = false;
        assert_eq!(modified.to_raw(), 0b0000_1010_0000_0110);
    }

    #[test]
    fn reset_key_cal_packet_validates_and_fits_64_bytes() {
        let pkt = build_reset_key_cal_packet(&[42, 43, 44, 45, 46]).unwrap();
        assert_eq!(pkt, vec![CMD_RESET_KEY_CALIBRATION, 5, 42, 43, 44, 45, 46]);
        let all: Vec<u8> = (0..NUM_KEYS as u8).collect();
        let full = build_reset_key_cal_packet(&all).unwrap();
        assert_eq!(full.len(), 63);
        assert!(build_reset_key_cal_packet(&[]).is_err());
        assert!(build_reset_key_cal_packet(&[61]).is_err());
    }

    #[test]
    fn physical_travel_scaling_and_key_cal_status() {
        // 3.4 mm switch: 1.70 mm is exactly 50% (128/255)
        let d34 = mm_to_dist_for(1.70, 3.4);
        assert_eq!(d34, 128);
        assert!((dist_to_mm_for(d34, 3.4) - 1.70).abs() < 0.02);
        assert!((dist_to_mm_for(255, 3.4) - 3.40).abs() < 0.001);
        // 3.5 mm switch: 1.75 mm is 50% (128/255)
        assert_eq!(mm_to_dist_for(1.75, 3.5), 128);
        assert!((dist_to_mm_for(255, 3.5) - 3.50).abs() < 0.001);
        // 4.0 mm switch: 2.00 mm is 50% (128/255)
        assert_eq!(mm_to_dist_for(2.00, 4.0), 128);
        assert!((dist_to_mm_for(255, 4.0) - 4.00).abs() < 0.001);

        let unsaved = KeyCalInfo { live_span: 1200, saved_span: 0 };
        assert!(!unsaved.is_saved());
        assert!(unsaved.needs_calibration());

        let clean = KeyCalInfo { live_span: 1230, saved_span: 1225 };
        assert!(clean.is_saved());
        assert!(!clean.is_unsaved_expansion());
        assert!(!clean.needs_calibration());

        let gaming_flex = KeyCalInfo { live_span: 1285, saved_span: 1225 };
        assert!(gaming_flex.is_saved());
        assert!(!gaming_flex.is_unsaved_expansion());
        assert!(!gaming_flex.needs_calibration());

        let expanded = KeyCalInfo { live_span: 1380, saved_span: 1225 };
        assert!(expanded.is_saved());
        assert!(expanded.is_unsaved_expansion());
        assert!(expanded.needs_calibration());
    }

    #[test]
    fn rgb_presets_mirror_all_eight_and_draft_diff_counts() {
        for pid in 0..8u8 {
            let (st, _layers) = rgb_preset_config(pid, false).expect("preset must exist");
            assert_eq!(st.preset_id, pid);
        }
        assert!(rgb_preset_config(8, false).is_none());

        let base = LibhmkStatus {
            version: 0x0108,
            profile: 0,
            options: LibhmkOptions::default(),
            keymaps: [[0; NUM_KEYS]; NUM_LAYERS],
            actuation: [Actuation::default(); NUM_KEYS],
            actuation_hd: None,
            advanced_keys: [AdvancedKey::default(); NUM_ADVANCED_KEYS],
            macros: [MacroNode::default(); NUM_MACRO_NODES],
            gamepad_buttons: [0; NUM_KEYS],
            gamepad_options: GamepadOptions::default(),
            rgb: Some(RgbGlobalState::default()),
            layers: [RgbLayer::default(); RGB_MAX_LAYERS],
            per_key: [RgbColor::default(); RGB_LED_COUNT],
            indicators: Some(RgbIndicators::default()),
            key_cal: None,
            switch_types: Some([SWITCH_TYPE_DEFAULT; NUM_KEYS]),
            health: None,
            perf_config: None,
            measured_scan_hz: None,
        };
        let mut draft = base.clone();
        assert!(base.settings_eq(&draft));
        assert_eq!(base.change_count(&draft), 0);

        // key_cal and board health telemetry differences do not make settings dirty
        draft.key_cal = Some([KeyCalInfo { live_span: 1200, saved_span: 1200 }; NUM_KEYS]);
        draft.health = Some(BoardHealth {
            vdda_mv: 3304,
            pb0_adc: 2485,
            pa4_adc: 3054,
            temp_deci_c: 375,
            sysclk_mhz: 168,
            brownout_active: false,
            fw_minor: 14,
            frame_seq: 42_000,
            ext: None,
        });
        draft.measured_scan_hz = Some(3015.5);
        assert!(base.settings_eq(&draft));
        assert_eq!(base.change_count(&draft), 0);

        // editing actuation + RGB layer + perf_config increments change_count cleanly
        draft.actuation[16].actuation_point = 64;
        draft.layers[0].opacity = 200;
        draft.perf_config = Some(PerfConfig {
            anti_touch: true,
            hyper_tachyon: true,
            tournament_safe: false,
            priority_key_mask: (1u64 << 37) | (1u64 << 39),
        });
        assert!(!base.settings_eq(&draft));
        assert_eq!(base.change_count(&draft), 3);
    }

    #[test]
    fn changed_ranges_splits_runs_and_respects_max_chunk() {
        let old = [0u8; 20];
        let mut new = old;
        assert!(changed_ranges(&old, &new, 14).is_empty());

        // Single change -> 1 range of length 1
        new[7] = 1;
        assert_eq!(changed_ranges(&old, &new, 14), vec![(7, 1)]);

        // Disjoint runs stay separate (avoiding flash writes to unchanged items)
        new[15] = 2;
        new[16] = 3;
        assert_eq!(changed_ranges(&old, &new, 14), vec![(7, 1), (15, 2)]);

        // Long contiguous run splits cleanly at max_chunk
        let all_new = [1u8; 20];
        assert_eq!(changed_ranges(&old, &all_new, 6), vec![(0, 6), (6, 6), (12, 6), (18, 2)]);
    }

    #[test]
    fn sp_boot_rejected_in_advanced_keys_and_macros() {
        let dks_bad = AdvancedKey {
            layer: 0,
            key: 5,
            data: AdvancedKeyData::Dks { keycodes: [0x02, 0xD4, 0, 0], bitmap: [1, 1, 0, 0], bottom_out_point: 200 },
        };
        assert!(validate_advanced_key_sp_boot(&dks_bad).is_err());

        let th_bad = AdvancedKey {
            layer: 0,
            key: 5,
            data: AdvancedKeyData::TapHold { tap_keycode: 0x27, hold_keycode: 0xD4, tapping_term: 180, hold_on_other_key_press: false },
        };
        assert!(validate_advanced_key_sp_boot(&th_bad).is_err());

        let tgl_bad = AdvancedKey { layer: 0, key: 5, data: AdvancedKeyData::Toggle { keycode: 0xD4, tapping_term: 200 } };
        assert!(validate_advanced_key_sp_boot(&tgl_bad).is_err());

        let ok_ak = AdvancedKey { layer: 0, key: 5, data: AdvancedKeyData::Toggle { keycode: 0x7C, tapping_term: 200 } };
        assert!(validate_advanced_key_sp_boot(&ok_ak).is_ok());

        let bad_macro = MacroNode { keycode: 0xD4, action: 2, delay: 10, next: MACRO_NODE_NONE };
        assert!(validate_macro_node_sp_boot(&bad_macro).is_err());
        let ok_macro = MacroNode { keycode: 0x02, action: 2, delay: 10, next: MACRO_NODE_NONE };
        assert!(validate_macro_node_sp_boot(&ok_macro).is_ok());
    }

    #[test]
    fn display_mm_is_strictly_monotonic_and_roundtrips_005_grid() {
        // Explicit regression checks for reported bounces
        assert_eq!(mm_to_dist_for(0.50, 3.4), 38);
        assert_eq!(format!("{:.2}", display_mm_for(38, 3.4)), "0.50");
        assert_eq!(mm_to_dist_for(1.50, 4.0), 96);
        assert_eq!(format!("{:.2}", display_mm_for(96, 4.0)), "1.50");

        for travel in [3.4f32, 3.5, 4.0] {
            // Strictly monotonic across all 256 raw u8 values
            let mut prev = -1.0f32;
            for d in 0..=255u8 {
                let v = display_mm_for(d, travel);
                assert!(
                    v > prev,
                    "display_mm_for must be strictly monotonic for travel={travel}: d={d} gave {v}, prev={prev}"
                );
                prev = v;
            }
            // Every 0.05 mm value in 0.10..=travel round-trips cleanly
            let max_step = (travel * 20.0).round() as i32;
            for step in 2..=max_step {
                let mm = step as f32 / 20.0;
                let d = mm_to_dist_for(mm, travel);
                let back = display_mm_for(d, travel);
                assert!(
                    (back - mm).abs() < 1e-4,
                    "0.05 mm round-trip mismatch for travel={travel}: mm={mm:.2} -> d={d} -> {back:.2}"
                );
            }
        }
    }

    fn sample_valid_backup() -> LibhmkBackup {
        let mut profiles = Vec::with_capacity(NUM_PROFILES);
        for p in 0..NUM_PROFILES {
            let mut actuation = vec![Actuation::default(); NUM_KEYS];
            if p == 1 {
                actuation[16] = Actuation { actuation_point: 32, rt_down: 10, rt_up: 10, continuous: true };
                actuation[29] = Actuation { actuation_point: 32, rt_down: 10, rt_up: 10, continuous: true };
            }
            let mut keymaps = vec![vec![0x01u8; NUM_KEYS]; NUM_LAYERS];
            keymaps[0][0] = 0x27; // Esc
            keymaps[1][27] = 0xD4; // existing factory Fn Layer 1 '\' SP_BOOT

            let mut advanced_keys = vec![AdvancedKey::default(); NUM_ADVANCED_KEYS];
            if p == 1 {
                advanced_keys[0] = AdvancedKey {
                    layer: 0,
                    key: 29,
                    data: AdvancedKeyData::NullBind { secondary_key: 31, behavior: 4, bottom_out_point: 220 },
                };
                advanced_keys[1] = AdvancedKey {
                    layer: 0,
                    key: 16,
                    data: AdvancedKeyData::Dks {
                        keycodes: [0x18, 0x7C, 0, 0],
                        bitmap: [0b10_00_00_01, 0b00_10_01_00, 0, 0],
                        bottom_out_point: 210,
                    },
                };
            }

            let mut gamepad_buttons = vec![0u8; NUM_KEYS];
            gamepad_buttons[16] = 16; // L-Stick Up

            let mut prof_macros = vec![MacroNode::default(); NUM_MACRO_NODES];
            if p == 1 {
                prof_macros[0] = MacroNode { keycode: 0x02, action: 2, delay: 25, next: 1 };
                prof_macros[1] = MacroNode { keycode: 0x03, action: 2, delay: 0, next: MACRO_NODE_NONE };
            }

            profiles.push(LibhmkProfileBackup {
                actuation,
                actuation_hd: None,
                keymaps,
                advanced_keys,
                gamepad_buttons,
                gamepad_options: GamepadOptions::default(),
                macros: Some(prof_macros),
            });
        }

        let macros = profiles[1].macros.clone().unwrap();
        let mut rgb_layers = vec![RgbLayer::default(); RGB_MAX_LAYERS];
        rgb_layers[0] = RgbLayer {
            fx_type: 6,
            blend: 0,
            dir: 0,
            speed: 128,
            width: 128,
            opacity: 255,
            color_a: RgbColor::new(0xFF, 0xC4, 0x00),
            color_b: RgbColor::new(0xFF, 0xFF, 0xFF),
        };
        let mut rgb_per_key = vec![RgbColor::default(); RGB_LED_COUNT];
        rgb_per_key[16] = RgbColor::new(0xA8, 0x55, 0xF7);

        LibhmkBackup {
            format_version: LIBHMK_BACKUP_FORMAT_VERSION,
            kind: LIBHMK_BACKUP_KIND.to_string(),
            created_at: "2026-12-02T04:00:00Z".to_string(),
            firmware_version: 0x0205,
            active_profile: 1,
            options: LibhmkOptions { xinput_enabled: true, high_polling_rate_enabled: true, raw_extra: 0 },
            macros,
            profiles,
            rgb: Some(RgbGlobalState { tachyon_mode: true, ..RgbGlobalState::default() }),
            rgb_layers,
            rgb_per_key,
            rgb_indicators: Some(RgbIndicators::default()),
            switch_types: Some(vec![1u8; NUM_KEYS]),
            perf_config: Some(PerfConfig {
                anti_touch: true,
                hyper_tachyon: true,
                tournament_safe: false,
                priority_key_mask: (1u64 << 37) | (1u64 << 39),
            }),
        }
    }

    #[test]
    fn backup_json_roundtrip_and_summary() {
        let backup = sample_valid_backup();
        backup.validate().expect("sample backup must be valid");

        let json = serde_json::to_string_pretty(&backup).expect("serialize backup");
        let parsed: LibhmkBackup = serde_json::from_str(&json).expect("deserialize backup");
        assert_eq!(parsed, backup);
        parsed.validate().expect("round-tripped backup must be valid");

        let summary = parsed.summary();
        assert!(summary.contains("Profile P2 active (4 profiles)"), "summary={summary}");
        assert!(summary.contains("2 RT keys"), "summary={summary}");
        assert!(summary.contains("2 Advanced Keys"), "summary={summary}");
        assert!(summary.contains("2 Macro steps"), "summary={summary}");
        assert!(summary.contains("Solid + 1 FX, Tachyon"), "summary={summary}");
        assert!(summary.contains("Anti-Touch, Tachyon 2.0 (2 keys)"), "summary={summary}");

        // Backward-compatibility: backup without per-profile macros or switch_types still parses & validates
        let mut legacy = backup.clone();
        legacy.switch_types = None;
        for p in &mut legacy.profiles {
            p.macros = None;
        }
        let legacy_json = serde_json::to_string(&legacy).unwrap();
        let legacy_parsed: LibhmkBackup = serde_json::from_str(&legacy_json).unwrap();
        assert_eq!(legacy_parsed, legacy);
        legacy_parsed.validate().unwrap();
        assert!(legacy_parsed.summary().contains("2 Macro steps"));
    }

    #[test]
    fn backup_validation_rejects_malformed_lengths_and_metadata() {
        let base = sample_valid_backup();
        let bad_cases: &[fn(&mut LibhmkBackup)] = &[
            |b| b.format_version = 2,
            |b| b.kind = "stock-he101".into(),
            |b| b.active_profile = 4,
            |b| { b.profiles.pop(); },
            |b| { b.profiles[0].actuation.pop(); },
            |b| { b.profiles[0].keymaps.pop(); },
            |b| { b.profiles[0].keymaps[2].pop(); },
            |b| { b.profiles[0].advanced_keys.pop(); },
            |b| { b.profiles[0].gamepad_buttons.pop(); },
            |b| b.profiles[0].gamepad_options.analog_curve = [[50, 0], [50, 85], [170, 170], [245, 255]],
            |b| { b.macros.pop(); },
            |b| { b.profiles[2].macros.as_mut().unwrap().pop(); },
            |b| { b.rgb_layers.pop(); },
            |b| { b.rgb_per_key.pop(); },
            |b| { b.switch_types.as_mut().unwrap().pop(); },
        ];
        for mutate in bad_cases {
            let mut bad = base.clone();
            mutate(&mut bad);
            assert!(bad.validate().is_err());
        }

        // rgb: None allows empty rgb_layers / rgb_per_key
        let mut no_rgb = base;
        no_rgb.rgb = None;
        no_rgb.rgb_layers.clear();
        no_rgb.rgb_per_key.clear();
        assert!(no_rgb.validate().is_ok());
        assert!(no_rgb.summary().contains("RGB: Off / Unsupported"));
    }

    #[test]
    fn backup_validation_rejects_sp_boot_injection_and_preserves_existing_keymap_slot() {
        let base = sample_valid_backup();
        let bad_cases: &[fn(&mut LibhmkBackup)] = &[
            |b| b.macros[5] = MacroNode { keycode: 0xD4, action: 2, delay: 10, next: MACRO_NODE_NONE },
            |b| b.profiles[3].macros.as_mut().unwrap()[0] = MacroNode { keycode: 0xD4, action: 1, delay: 0, next: MACRO_NODE_NONE },
            |b| b.profiles[0].advanced_keys[0] = AdvancedKey {
                layer: 0, key: 5, data: AdvancedKeyData::Dks { keycodes: [0x02, 0xD4, 0, 0], bitmap: [1, 1, 0, 0], bottom_out_point: 200 },
            },
            |b| b.profiles[0].advanced_keys[0] = AdvancedKey {
                layer: 0, key: 5, data: AdvancedKeyData::TapHold { tap_keycode: 0x27, hold_keycode: 0xD4, tapping_term: 180, hold_on_other_key_press: false },
            },
            |b| b.profiles[0].advanced_keys[0] = AdvancedKey {
                layer: 0, key: 5, data: AdvancedKeyData::Toggle { keycode: 0xD4, tapping_term: 200 },
            },
        ];
        for mutate in bad_cases {
            let mut bad = base.clone();
            mutate(&mut bad);
            assert!(bad.validate().is_err());
        }

        // Keymap SP_BOOT validation preserves existing Layer 1 '\' (index 27) across all 4 profiles
        let mut current_keymaps = [[[0x01u8; NUM_KEYS]; NUM_LAYERS]; NUM_PROFILES];
        for prof in &mut current_keymaps {
            prof[1][27] = 0xD4;
        }
        assert!(base.validate_keymaps_against(&current_keymaps).is_ok());

        // Injecting SP_BOOT onto a new key in any profile/layer is rejected before writing
        let mut injected = base.clone();
        injected.profiles[2].keymaps[0][10] = 0xD4;
        assert!(injected.validate_keymaps_against(&current_keymaps).is_err());
    }

    #[test]
    fn rgb_indicators_defaults_flags_and_wire_roundtrip() {
        let def = RgbIndicators::default();
        assert_eq!(def.flags, RGB_IND_DEFAULT_FLAGS);
        assert_eq!(def.flags, 0x3F);
        assert!(def.caps_enabled() && def.fn_enabled() && def.smart_groups());
        assert!(def.dim_unmapped() && def.show_in_tachyon() && def.active_profile_highlight());
        assert_eq!(def.caps_color, RgbColor::from_u32(0xFF_FF_FF));
        assert_eq!(def.fn_layer_colors, [
            RgbColor::from_u32(0x00_D4_FF),
            RgbColor::from_u32(0xC0_84_FC),
            RgbColor::from_u32(0x34_D3_99),
        ]);
        assert_eq!(def.group_nav_color, RgbColor::from_u32(0xFF_C4_00));
        assert_eq!(def.group_fkey_color, RgbColor::from_u32(0x38_BD_F8));
        assert_eq!(def.group_media_color, RgbColor::from_u32(0x34_D3_99));
        assert_eq!(def.group_sys_color, RgbColor::from_u32(0xC0_84_FC));

        let mut custom = def;
        custom.set_flag(RGB_IND_FN_SMART_GROUPS, false);
        custom.set_flag(RGB_IND_SHOW_IN_TACHYON, false);
        assert!(!custom.smart_groups() && !custom.show_in_tachyon());
        custom.set_flag(RGB_IND_SHOW_IN_TACHYON, true);
        assert!(custom.show_in_tachyon());
        custom.caps_color = RgbColor::new(1, 2, 3);
        custom.fn_layer_colors[2] = RgbColor::new(4, 5, 6);
        custom.group_sys_color = RgbColor::new(7, 8, 9);

        let wire = custom.to_wire();
        assert_eq!(wire.len(), 26);
        assert_eq!(wire[0], custom.flags);
        assert_eq!(wire[1], 0);
        assert_eq!(&wire[2..5], &[1, 2, 3]);
        assert_eq!(&wire[11..14], &[4, 5, 6]);
        assert_eq!(&wire[23..26], &[7, 8, 9]);
        assert_eq!(RgbIndicators::from_wire(&wire).unwrap(), custom);
        assert!(RgbIndicators::from_wire(&wire[..25]).is_err());

        // Legacy JSON backup without `rgb_indicators` deserializes cleanly as None
        let mut legacy = sample_valid_backup();
        legacy.rgb_indicators = None;
        let json = serde_json::to_string(&legacy).unwrap();
        assert!(!json.contains("rgb_indicators"));
        let parsed: LibhmkBackup = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.rgb_indicators, None);
        parsed.validate().unwrap();
    }

    #[test]
    fn switch_types_0xec_0xed_encode_decode_and_sanitize() {
        assert_eq!(CMD_GET_SWITCH_TYPES, 0xEC);
        assert_eq!(CMD_SET_SWITCH_TYPES, 0xED);

        for id in 3..=9u8 {
            assert_eq!(sanitize_switch_type(id), id);
        }
        for bad in [0u8, 1, 2, 10, 11, 12, 255] {
            assert_eq!(sanitize_switch_type(bad), SWITCH_TYPE_DEFAULT);
        }

        let mut input = [SWITCH_TYPE_DEFAULT; NUM_KEYS];
        input[0] = 3;   // 3.4 mm
        input[16] = 5;  // 4.0 mm
        input[37] = 3;  // Raptor HE V2 (3.4 mm)
        input[42] = 10; // broken Stock HE 1.01 ID -> normalized to 4
        input[43] = 11; // broken Stock HE 1.01 ID -> normalized to 4
        input[60] = 99; // invalid -> normalized to 4

        let req = encode_switch_types_request(&input);
        assert_eq!(req.len(), 62);
        assert_eq!(req[0], CMD_SET_SWITCH_TYPES);
        assert_eq!(req[1], 3);
        assert_eq!(req[1 + 16], 5);
        assert_eq!(req[1 + 37], 3);
        assert_eq!(req[1 + 42], SWITCH_TYPE_DEFAULT);
        assert_eq!(req[1 + 43], SWITCH_TYPE_DEFAULT);
        assert_eq!(req[1 + 60], SWITCH_TYPE_DEFAULT);

        // Decode 64-byte Raw HID reply for 0xEC
        let mut rep = [0u8; 64];
        rep[0] = CMD_GET_SWITCH_TYPES;
        rep[1..62].copy_from_slice(&req[1..62]);
        rep[1 + 50] = 11; // even if corrupt/broken byte arrives on wire, decoder normalizes to 4
        let decoded = decode_switch_types_reply(&rep).unwrap();
        assert_eq!(decoded[0], 3);
        assert_eq!(decoded[16], 5);
        assert_eq!(decoded[37], 3);
        assert_eq!(decoded[42], 4);
        assert_eq!(decoded[50], 4);

        // Reject wrong opcode or short reply
        let mut wrong_op = rep;
        wrong_op[0] = CMD_UNKNOWN;
        assert!(decode_switch_types_reply(&wrong_op).is_err());
        assert!(decode_switch_types_reply(&rep[..61]).is_err());

        // Release detection distinguishes v2.10 vs v2.09
        let mut st = LibhmkStatus {
            version: 0x0108,
            profile: 0,
            options: LibhmkOptions::default(),
            keymaps: [[0; NUM_KEYS]; NUM_LAYERS],
            actuation: [Actuation::default(); NUM_KEYS],
            actuation_hd: None,
            advanced_keys: [AdvancedKey::default(); NUM_ADVANCED_KEYS],
            macros: [MacroNode::default(); NUM_MACRO_NODES],
            gamepad_buttons: [0; NUM_KEYS],
            gamepad_options: GamepadOptions::default(),
            rgb: Some(RgbGlobalState::default()),
            layers: [RgbLayer::default(); RGB_MAX_LAYERS],
            per_key: [RgbColor::default(); RGB_LED_COUNT],
            indicators: Some(RgbIndicators::default()),
            key_cal: None,
            switch_types: Some([SWITCH_TYPE_DEFAULT; NUM_KEYS]),
            health: None,
            perf_config: None,
            measured_scan_hz: None,
        };
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.10"));
        st.switch_types = None;
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.09"));
    }

    #[test]
    fn health_0xee_decode_and_v211_release_detection() {
        assert_eq!(CMD_GET_HEALTH, 0xEE);

        // Normal telemetry packet
        let mut rep = [0u8; 64];
        rep[0] = CMD_GET_HEALTH;
        rep[1..3].copy_from_slice(&3302u16.to_le_bytes());
        rep[3..5].copy_from_slice(&2048u16.to_le_bytes());
        rep[5..7].copy_from_slice(&1987u16.to_le_bytes());
        rep[7..9].copy_from_slice(&384i16.to_le_bytes()); // 38.4 C
        rep[9..11].copy_from_slice(&168u16.to_le_bytes());
        rep[11] = 0; // no brownout
        rep[12] = 0; // reserved
        rep[13..17].copy_from_slice(&0x1234_5678u32.to_le_bytes());

        let h = decode_health_reply(&rep).unwrap();
        assert_eq!(h.vdda_mv, 3302);
        assert!((h.vdda_v() - 3.302).abs() < 1e-5);
        assert_eq!(h.pb0_adc, 2048);
        assert_eq!(h.pa4_adc, 1987);
        assert_eq!(h.temp_deci_c, 384);
        assert!((h.temp_c() - 38.4).abs() < 1e-4);
        assert_eq!(h.sysclk_mhz, 168);
        assert!(!h.brownout_active);
        assert_eq!(h.frame_seq, 0x1234_5678);

        // Negative temperature + brownout active
        let mut cold_bo = rep;
        cold_bo[1..3].copy_from_slice(&2890u16.to_le_bytes());
        cold_bo[7..9].copy_from_slice(&(-55i16).to_le_bytes()); // -5.5 C
        cold_bo[11] = 1;
        let h2 = decode_health_reply(&cold_bo).unwrap();
        assert_eq!(h2.vdda_mv, 2890);
        assert_eq!(h2.temp_deci_c, -55);
        assert!((h2.temp_c() - (-5.5)).abs() < 1e-4);
        assert!(h2.brownout_active);

        // Reject short packet or wrong opcode
        assert!(decode_health_reply(&rep[..16]).is_err());
        let mut bad_op = rep;
        bad_op[0] = CMD_UNKNOWN;
        assert!(decode_health_reply(&bad_op).is_err());

        // Release detection distinguishes v2.11 vs v2.10 vs v2.09
        let mut st = LibhmkStatus {
            version: 0x0108,
            profile: 0,
            options: LibhmkOptions::default(),
            keymaps: [[0; NUM_KEYS]; NUM_LAYERS],
            actuation: [Actuation::default(); NUM_KEYS],
            actuation_hd: None,
            advanced_keys: [AdvancedKey::default(); NUM_ADVANCED_KEYS],
            macros: [MacroNode::default(); NUM_MACRO_NODES],
            gamepad_buttons: [0; NUM_KEYS],
            gamepad_options: GamepadOptions::default(),
            rgb: Some(RgbGlobalState::default()),
            layers: [RgbLayer::default(); RGB_MAX_LAYERS],
            per_key: [RgbColor::default(); RGB_LED_COUNT],
            indicators: Some(RgbIndicators::default()),
            key_cal: None,
            switch_types: Some([SWITCH_TYPE_DEFAULT; NUM_KEYS]),
            health: Some(h),
            perf_config: None,
            measured_scan_hz: Some(3015.0),
        };
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.11"));
        let mut h12 = h;
        h12.fw_minor = 12;
        st.health = Some(h12);
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.12"));
        let mut h13 = h;
        h13.fw_minor = 13;
        st.health = Some(h13);
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.13"));
        let mut h14 = h;
        h14.fw_minor = 14;
        st.health = Some(h14);
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.14"));
        st.health = None;
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.10"));
        st.switch_types = None;
        assert_eq!(st.detected_release_version().as_deref(), Some("v2.09"));
    }

    #[test]
    fn perf_config_0xef_0xf0_wire_roundtrip_and_limits() {
        assert_eq!(CMD_GET_PERF_CONFIG, 0xEF);
        assert_eq!(CMD_SET_PERF_CONFIG, 0xF0);
        assert_eq!(PERF_FLAG_ANTI_TOUCH, 0x01);
        assert_eq!(PERF_FLAG_HYPER_TACHYON, 0x02);
        assert_eq!(PERF_FLAG_TOURNAMENT_SAFE, 0x04);
        assert_eq!(PERF_FLAGS_MASK, 0x07);
        assert_eq!(PERF_MAX_PRIORITY_KEYS, 8);
        assert_eq!(PERF_MAX_PRIORITY_MUXES, 4);
        assert_eq!(PERF_CONFIG_WIRE_LEN, 16);

        let mut cfg = PerfConfig::default();
        assert!(!cfg.anti_touch && !cfg.hyper_tachyon && !cfg.tournament_safe && cfg.priority_key_mask == 0);
        assert_eq!(cfg.priority_key_count(), 0);
        assert_eq!(cfg.priority_mux_count(), 0);
        assert_eq!(cfg.estimated_priority_scan_hz(), None);
        assert_eq!(cfg.estimated_other_scan_hz(), 5_245);

        // Toggle osu! L (37) + ' (39) and enable all 3 flags (including Tournament Safe bit 2)
        cfg.anti_touch = true;
        cfg.hyper_tachyon = true;
        cfg.tournament_safe = true;
        assert!(cfg.toggle_priority_key(37));
        assert!(cfg.toggle_priority_key(39));
        assert_eq!(cfg.priority_keys(), vec![37, 39]);
        assert_eq!(cfg.priority_key_count(), 2);
        assert_eq!(cfg.priority_mux_count(), 2);
        // Loop 1/2 math: 2-mux L+' -> ~19.2 kHz priority, ~2.40 kHz other
        let hz = cfg.estimated_priority_scan_hz().unwrap();
        assert!((19_000..=19_400).contains(&hz), "unexpected 2-mux rate: {hz}");
        assert!((2_350..=2_450).contains(&cfg.estimated_other_scan_hz()));

        // Verify WASD (3 muxes: 0,4,5) -> ~14.7 kHz prio / ~1.84 kHz BG
        let mut wasd = PerfConfig::default();
        wasd.set_priority_keys(&[16, 29, 30, 31]);
        assert_eq!(wasd.priority_mux_count(), 3);
        let wasd_hz = wasd.estimated_priority_scan_hz().unwrap();
        assert!((14_500..=14_900).contains(&wasd_hz), "unexpected WASD rate: {wasd_hz}");
        assert!((1_800..=1_880).contains(&wasd.estimated_other_scan_hz()));

        // Verify 1-key Z (mux 7) -> ~27.1 kHz prio
        let mut one_key = PerfConfig::default();
        one_key.set_priority_keys(&[42]);
        let one_hz = one_key.estimated_priority_scan_hz().unwrap();
        assert!((26_900..=27_300).contains(&one_hz), "unexpected 1-key rate: {one_hz}");

        // Encode 17-byte 0xF0 request and verify exact byte layout
        let req = encode_perf_config_request(&cfg).unwrap();
        assert_eq!(req.len(), 17);
        assert_eq!(req[0], CMD_SET_PERF_CONFIG);
        assert_eq!(
            req[1],
            PERF_FLAG_ANTI_TOUCH | PERF_FLAG_HYPER_TACHYON | PERF_FLAG_TOURNAMENT_SAFE
        );
        assert_eq!(&req[2..9], &[0u8; 7]);
        let expected_mask = (1u64 << 37) | (1u64 << 39);
        assert_eq!(u64::from_le_bytes(req[9..17].try_into().unwrap()), expected_mask);

        // Decode 64-byte 0xEF reply
        let mut rep = [0u8; 64];
        rep[0] = CMD_GET_PERF_CONFIG;
        rep[1..17].copy_from_slice(&req[1..17]);
        let decoded = decode_perf_config_reply(&rep).unwrap();
        assert_eq!(decoded, cfg);

        // Reject wrong opcode / short reply
        assert!(decode_perf_config_reply(&rep[..16]).is_err());
        let mut bad_op = rep;
        bad_op[0] = CMD_UNKNOWN;
        assert!(decode_perf_config_reply(&bad_op).is_err());

        // High reserved flag bits (3..7) and key bits >= 61 are masked safely on decode
        let mut masked_rep = rep;
        masked_rep[1] = 0xFA; // bit 1 set, bit 0 clear, bit 2 clear, upper bits garbage
        masked_rep[9..17].copy_from_slice(&((1u64 << 63) | (1u64 << 16)).to_le_bytes());
        let masked_dec = decode_perf_config_reply(&masked_rep).unwrap();
        assert!(!masked_dec.anti_touch);
        assert!(masked_dec.hyper_tachyon);
        assert!(!masked_dec.tournament_safe);
        assert_eq!(masked_dec.priority_keys(), vec![16]);

        // Enforce <= 8 keys AND <= 4 distinct muxes
        let mut full = PerfConfig::default();
        for k in 0..8 {
            assert!(full.toggle_priority_key(k)); // keys 0..8 span 3 muxes (1, 2, 6)
        }
        assert_eq!(full.priority_key_count(), 8);
        assert_eq!(full.priority_mux_count(), 3);
        let full_hz = full.estimated_priority_scan_hz().unwrap();
        assert!((13_500..=14_500).contains(&full_hz), "unexpected 8-key 3-mux rate: {full_hz}");
        assert!(!full.toggle_priority_key(9)); // 9th key blocked
        assert!(!full.toggle_priority_key(61)); // out of range blocked
        assert!(full.toggle_priority_key(3)); // removing existing key succeeds
        assert_eq!(full.priority_key_count(), 7);

        // Enforce <= 4 distinct muxes cap cleanly even with < 8 keys:
        // Pick 4 keys on 4 distinct muxes: key 29 (M0), key 0 (M1), key 1 (M2), key 28 (M3)
        let mut four_mux = PerfConfig::default();
        for k in [29, 0, 1, 28] {
            assert!(four_mux.toggle_priority_key(k));
        }
        assert_eq!(four_mux.priority_mux_count(), 4);
        // Adding another key on an existing mux (key 31 is M0) succeeds!
        assert!(four_mux.toggle_priority_key(31));
        assert_eq!(four_mux.priority_key_count(), 5);
        assert_eq!(four_mux.priority_mux_count(), 4);
        // Adding a 5th distinct mux (key 16 is M4) is blocked!
        assert!(!four_mux.toggle_priority_key(16));
        assert!(!four_mux.can_add_priority_key(16));

        // 5-mux mask rejects on encode (0xF0) and backup validate, but decodes tolerantly for v2.14 upgrade!
        let five_mux = PerfConfig {
            anti_touch: false,
            hyper_tachyon: true,
            tournament_safe: false,
            priority_key_mask: (1u64 << 29) | (1u64 << 0) | (1u64 << 1) | (1u64 << 28) | (1u64 << 16),
        };
        assert_eq!(five_mux.priority_mux_count(), 5);
        assert!(encode_perf_config_request(&five_mux).is_err());
        let mut legacy_five_rep = [0u8; 64];
        legacy_five_rep[0] = CMD_GET_PERF_CONFIG;
        legacy_five_rep[1] = PERF_FLAG_HYPER_TACHYON;
        legacy_five_rep[9..17].copy_from_slice(&five_mux.priority_key_mask.to_le_bytes());
        let mut decoded_five = decode_perf_config_reply(&legacy_five_rep).unwrap();
        assert_eq!(decoded_five.priority_mux_count(), 5);
        decoded_five.trim_to_max_muxes();
        assert_eq!(decoded_five.priority_mux_count(), 4);
        assert!(encode_perf_config_request(&decoded_five).is_ok());

        let over_mask = PerfConfig {
            anti_touch: false,
            hyper_tachyon: true,
            tournament_safe: false,
            priority_key_mask: 0x1FF,
        };
        assert!(encode_perf_config_request(&over_mask).is_err());
        let mut over_rep = [0u8; 64];
        over_rep[0] = CMD_GET_PERF_CONFIG;
        over_rep[9..17].copy_from_slice(&0x1FFu64.to_le_bytes());
        assert!(decode_perf_config_reply(&over_rep).is_err());

        // Backup validation: legacy JSON without perf_config deserializes as None
        let mut legacy = sample_valid_backup();
        legacy.perf_config = None;
        let json = serde_json::to_string(&legacy).unwrap();
        assert!(!json.contains("perf_config"));
        let parsed: LibhmkBackup = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.perf_config, None);
        parsed.validate().unwrap();

        // Backup validation rejects > 8 keys, > 4 muxes, or reserved key bits >= 61
        let mut bad_backup = sample_valid_backup();
        bad_backup.perf_config = Some(over_mask);
        assert!(bad_backup.validate().is_err());
        bad_backup.perf_config = Some(five_mux);
        assert!(bad_backup.validate().is_err());
        bad_backup.perf_config = Some(PerfConfig {
            anti_touch: false,
            hyper_tachyon: true,
            tournament_safe: false,
            priority_key_mask: 1u64 << 62,
        });
        assert!(bad_backup.validate().is_err());

        // Verify all preset keys are valid indices within 0..61, <= 8 keys, and <= 4 muxes
        for &(name, keys) in PERF_PRIORITY_PRESETS {
            assert!(!name.is_empty());
            assert!(keys.len() <= PERF_MAX_PRIORITY_KEYS);
            let mut pc = PerfConfig::default();
            pc.set_priority_keys(keys);
            assert_eq!(pc.priority_key_count(), keys.len(), "preset {name} exceeded mux cap");
            assert!(pc.priority_mux_count() <= PERF_MAX_PRIORITY_MUXES);
            for &k in keys {
                assert!(k < NUM_KEYS, "preset {name} has out-of-range key {k}");
            }
        }

        // Web -> Desktop JSON interop: keys 53..60 exceed JS MAX_SAFE_INTEGER and export as strings
        let space_mask = 1u64 << 56; // Spacebar = key 56 = 72057594037927936
        let from_dec_str: PerfConfig = serde_json::from_str(&format!(
            r#"{{"anti_touch":false,"hyper_tachyon":true,"priority_key_mask":"{space_mask}"}}"#
        ))
        .expect("decimal string mask must deserialize cleanly");
        assert_eq!(from_dec_str.priority_key_mask, space_mask);
        assert!(!from_dec_str.tournament_safe);
        assert_eq!(from_dec_str.priority_keys(), vec![56]);

        let from_hex_str: PerfConfig = serde_json::from_str(
            r#"{"anti_touch":true,"hyper_tachyon":true,"tournament_safe":true,"priority_key_mask":"0x100000000000000"}"#,
        )
        .expect("0x-hex string mask must deserialize cleanly");
        assert_eq!(from_hex_str.priority_key_mask, space_mask);
        assert!(from_hex_str.anti_touch && from_hex_str.tournament_safe);

        let from_int: PerfConfig = serde_json::from_str(&format!(
            r#"{{"anti_touch":false,"hyper_tachyon":true,"priority_key_mask":{space_mask}}}"#
        ))
        .expect("integer u64 mask must deserialize cleanly");
        assert_eq!(from_int.priority_key_mask, space_mask);

        assert!(serde_json::from_str::<PerfConfig>(
            r#"{"anti_touch":false,"hyper_tachyon":true,"priority_key_mask":"not-a-mask"}"#
        ).is_err());
        assert!(serde_json::from_str::<PerfConfig>(
            r#"{"anti_touch":false,"hyper_tachyon":true,"priority_key_mask":-1}"#
        ).is_err());
    }

    #[test]
    fn act2_0xf1_0xf2_0xf3_wire_roundtrip_and_001mm_monotonicity() {
        assert_eq!(CMD_GET_ACTUATION_HD, 0xF1);
        assert_eq!(CMD_SET_ACTUATION_HD, 0xF2);
        assert_eq!(CMD_ANALOG_INFO_HD, 0xF3);

        // Packed bit layout verification against loop2_dsp_spec.md §4
        let sample = ActuationHd {
            act_5um: 70,     // 0.35 mm
            rt_down_5um: 14, // 0.07 mm
            rt_up_5um: 22,   // 0.11 mm
            continuous: true,
        };
        let packed = sample.to_packed().unwrap();
        assert_eq!(packed & 0x3FF, 70);
        assert_eq!((packed >> 10) & 0x3FF, 14);
        assert_eq!((packed >> 20) & 0x3FF, 22);
        assert_eq!((packed >> 30) & 1, 1);
        assert_eq!((packed >> 31) & 1, 1);
        assert!(ActuationHd::is_packed_valid(packed));
        assert_eq!(ActuationHd::from_packed(packed), sample);

        // Bounds checks: act_5um < 2 or > 800 rejected
        assert!(ActuationHd { act_5um: 0, ..sample }.to_packed().is_err());
        assert!(ActuationHd { act_5um: 1, ..sample }.to_packed().is_err());
        assert!(ActuationHd { act_5um: 801, ..sample }.to_packed().is_err());
        assert!(ActuationHd { rt_down_5um: 801, ..sample }.to_packed().is_err());
        assert!(ActuationHd { rt_up_5um: 801, ..sample }.to_packed().is_err());

        // 0xF2 encode + 0xF1 decode chunk roundtrip (15 keys max = 64 B)
        let chunk: Vec<ActuationHd> = (0..15u16)
            .map(|i| ActuationHd {
                act_5um: 20 + i * 2,
                rt_down_5um: 10 + i * 2,
                rt_up_5um: 12 + i * 2,
                continuous: i % 2 == 0,
            })
            .collect();
        let req = encode_actuation_hd_range(2, 15, &chunk).unwrap();
        assert_eq!(req.len(), 64);
        assert_eq!(&req[..4], &[CMD_SET_ACTUATION_HD, 2, 15, 15]);
        let mut rep = [0u8; 64];
        rep[0] = CMD_GET_ACTUATION_HD;
        rep[1..61].copy_from_slice(&req[4..64]);
        let dec = decode_actuation_hd_chunk(&rep, 15).unwrap();
        assert_eq!(dec.len(), 15);
        for (i, (hd, valid)) in dec.into_iter().enumerate() {
            assert!(valid);
            assert_eq!(hd, chunk[i]);
        }

        // 0xF3 live micron telemetry decode roundtrip
        let mut analog_rep = [0u8; 64];
        analog_rep[0] = CMD_ANALOG_INFO_HD;
        for i in 0..15u16 {
            let b = 1 + (i as usize) * 4;
            let adc = 1024 + i * 50;
            let um = i * 250;
            analog_rep[b..b + 2].copy_from_slice(&adc.to_le_bytes());
            analog_rep[b + 2..b + 4].copy_from_slice(&um.to_le_bytes());
        }
        let analog_dec = decode_analog_hd_chunk(&analog_rep, 15).unwrap();
        assert_eq!(analog_dec[0], (1024, 0));
        assert_eq!(analog_dec[14], (1024 + 14 * 50, 14 * 250));
        let mut bad_analog = analog_rep;
        bad_analog[0] = CMD_UNKNOWN;
        assert!(decode_analog_hd_chunk(&bad_analog, 15).is_err());

        // 100.0% strict 0.01 mm quantization monotonicity & lossless roundtrip across ALL 6 switch curves (Types 3..=8)
        for sw_id in 3..=8u8 {
            let travel = crate::switches::get(sw_id).unwrap().travel_max;
            let max_step = (travel * 100.0).round() as u16;
            let mut prev_u5 = 0u16;
            for step in 1..=max_step {
                let mm = step as f32 / 100.0;
                let u5 = ActuationHd::mm_to_5um(mm);
                assert!(
                    u5 > prev_u5,
                    "0.01 mm step must be strictly monotonic on switch type {sw_id}: step={step} u5={u5} prev={prev_u5}"
                );
                assert_eq!(u5, step * 2, "0.01 mm = exact 2 × 5 um");
                let back = ActuationHd::five_um_to_mm(u5);
                assert!(
                    (back - mm).abs() < 1e-5,
                    "0.01 mm roundtrip mismatch on switch type {sw_id}: {mm} -> {u5} -> {back}"
                );
                prev_u5 = u5;
            }
        }
    }

    #[test]
    fn health_0xee_extended_v215_decode_and_v214_backwards_compat() {
        let mut rep = [0u8; 64];
        rep[0] = CMD_GET_HEALTH;
        rep[1..3].copy_from_slice(&3298u16.to_le_bytes());
        rep[3..5].copy_from_slice(&2048u16.to_le_bytes());
        rep[5..7].copy_from_slice(&1990u16.to_le_bytes());
        rep[7..9].copy_from_slice(&362i16.to_le_bytes());
        rep[9..11].copy_from_slice(&168u16.to_le_bytes());
        rep[11] = 0;
        rep[12] = 15; // v2.15
        rep[13..17].copy_from_slice(&99_000u32.to_le_bytes());
        // Extended 24-byte tail (bytes 17..=40) per #31
        rep[17..19].copy_from_slice(&24u16.to_le_bytes());      // scan_to_usb_us
        rep[19..21].copy_from_slice(&94u16.to_le_bytes());      // sof_jitter_us_x10 = 9.4 us
        rep[21..23].copy_from_slice(&3260u16.to_le_bytes());    // min_vdda_mv
        rep[23..27].copy_from_slice(&12u32.to_le_bytes());      // wl_erase_count
        rep[27..29].copy_from_slice(&1u16.to_le_bytes());       // pvm_brownout_count
        let feats = HEALTH_FEAT_ACT2_HD
            | HEALTH_FEAT_SOF_PHASE_LOCK
            | HEALTH_FEAT_PVM_2V9_GUARD
            | HEALTH_FEAT_TOURNAMENT_SAFE_AVAIL
            | HEALTH_FEAT_SOF_LOCKED_NOW
            | HEALTH_FEAT_TOURNAMENT_ACTIVE;
        rep[29..33].copy_from_slice(&feats.to_le_bytes());
        rep[33..35].copy_from_slice(&3u16.to_le_bytes());       // active_prio_muxes
        rep[35..37].copy_from_slice(&32800u16.to_le_bytes());   // vdda_scale_q15
        rep[37..39].copy_from_slice(&(-420i16).to_le_bytes());  // thermal_span_ppm
        rep[39..41].copy_from_slice(&0u16.to_le_bytes());       // reserved_ext

        let h = decode_health_reply(&rep).unwrap();
        assert_eq!(h.fw_minor, 15);
        let ext = h.ext.expect("v2.15 must decode extended health tail");
        assert_eq!(ext.scan_to_usb_us, 24);
        assert!((ext.sof_jitter_us() - 9.4).abs() < 1e-4);
        assert_eq!(ext.min_vdda_mv, 3260);
        assert_eq!(ext.wl_erase_count, 12);
        assert_eq!(ext.pvm_brownout_count, 1);
        assert!(ext.sof_locked_now());
        assert!(ext.tournament_active());
        assert!(!ext.magnetic_anomaly());
        assert_eq!(ext.active_prio_muxes, 3);
        assert_eq!(ext.vdda_scale_q15, 32800);
        assert_eq!(ext.thermal_span_ppm, -420);

        // v2.14 reply (fw_minor = 14) must yield ext == None even on 64-byte buffer
        let mut rep_v14 = rep;
        rep_v14[12] = 14;
        let h14 = decode_health_reply(&rep_v14).unwrap();
        assert_eq!(h14.ext, None);
    }
}
