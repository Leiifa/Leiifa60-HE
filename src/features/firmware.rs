//! What each firmware version is known to support.
//!
//! Every write the CLI makes is checked against this table first. Only firmware
//! versions that were probed on real hardware get a full table; anything else
//! is treated as read-only, so a firmware update from MADLIONS can't make this
//! tool send a packet the new firmware reads differently.
//!
//! HE 1.01 was probed read-only on 2026-11-30 (MAD60 HE V2, VIA protocol 9).
//! See docs/firmware-map.md for every request and reply.

use anyhow::{Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Firmware this table was verified on, or "unknown".
    pub verified_on: &'static str,
    /// Keymap read/write (VIA 0x04/0x05/0x12/0x13).
    pub keymap: bool,
    /// Macros (VIA 0x0C-0x0F).
    pub macros: bool,
    /// Backlight effect, brightness, speed, colour (VIA 0x08/0x07, channel 0x41).
    pub lighting: bool,
    /// Per-key colours (channels 0x42/0x45, save 0x96 0x12).
    pub custom_colors: bool,
    /// Separate case light (0x96 0x21). Not fitted on the MAD60 HE V2.
    pub box_light: bool,
    /// Actuation, rapid trigger, deadzone (0x96 0x03/0x07/0x0B/0x0D/0x0E).
    pub travel: bool,
    /// Per-key switch type (0x96 0x10).
    pub switch_type: bool,
    /// Calibration and live depth (0x96 0x18/0x19/0x1C/0x1F).
    pub calibration: bool,
    /// Competitive mode (0x96 0x1E) and false-touch prevention (0x96 0x1D).
    pub mode_switches: bool,
    /// WASD swap, Mac mode, Win lock, NKRO (0x96 0x11).
    pub features: bool,
    /// DKS slots (0x96 0x0F).
    pub dks: bool,
    /// Hold/tap and toggle keys, stored as Vial tap dance (0xFE 0x0D).
    pub tap_dance: bool,
    /// Rappy Snappy / SOCD key pairs (0x96 0x20).
    pub key_pairs: bool,
    /// Travel-range report (0x96 0x24). Answers with zeros on this model.
    pub travel_info: bool,
}

/// MAD60 HE V2, HE firmware 1.01: every feature the web app offers answered
/// with sensible data, except the box light (no hardware) and the travel-range
/// report (zeros).
pub const FIRMWARE_1_01: Capabilities = Capabilities {
    verified_on: "1.01",
    keymap: true,
    macros: true,
    lighting: true,
    custom_colors: true,
    box_light: false,
    travel: true,
    switch_type: true,
    calibration: true,
    mode_switches: true,
    features: true,
    dks: true,
    tap_dance: true,
    key_pairs: true,
    travel_info: false,
};

/// Unknown firmware: reads still work, every write is refused.
pub const UNKNOWN: Capabilities = Capabilities {
    verified_on: "unknown",
    keymap: false,
    macros: false,
    lighting: false,
    custom_colors: false,
    box_light: false,
    travel: false,
    switch_type: false,
    calibration: false,
    mode_switches: false,
    features: false,
    dks: false,
    tap_dance: false,
    key_pairs: false,
    travel_info: false,
};

pub fn capabilities(he_version: &str) -> Capabilities {
    match he_version {
        "1.01" => FIRMWARE_1_01,
        _ => UNKNOWN,
    }
}

impl Capabilities {
    /// Fail with a clear message if `allowed` is false.
    pub fn require(&self, allowed: bool, what: &str) -> Result<()> {
        if !allowed {
            if self.verified_on == "unknown" {
                bail!(
                    "{what}: this firmware version has not been checked with madctl, so writes are blocked. \
                     Reads still work. Use --unverified-firmware to write anyway (take a backup first)."
                );
            }
            bail!("{what} is not supported by firmware {}", self.verified_on);
        }
        Ok(())
    }

    /// Rows for `madctl firmware`.
    pub fn rows(&self) -> Vec<(&'static str, bool)> {
        vec![
            ("Keymap", self.keymap),
            ("Macros", self.macros),
            ("Backlight effect", self.lighting),
            ("Per-key colours", self.custom_colors),
            ("Case light", self.box_light),
            ("Actuation / rapid trigger / deadzone", self.travel),
            ("Switch type", self.switch_type),
            ("Calibration / live depth", self.calibration),
            ("Competitive mode / false-touch prevention", self.mode_switches),
            ("WASD swap / Mac mode / Win lock / NKRO", self.features),
            ("Dynamic keystroke (DKS)", self.dks),
            ("Hold-tap (MT) / toggle (TGL)", self.tap_dance),
            ("Rappy Snappy / SOCD pairs", self.key_pairs),
            ("Travel-range report", self.travel_info),
        ]
    }
}

/// Write paths confirmed on real hardware for HE 1.01: written, read back,
/// seen by the web driver, and still there after unplugging.
/// Format: (area, what was tested, date).
pub const WRITE_VERIFIED_1_01: &[(&str, &str, &str)] = &[
    ("Backlight effect", "colour #002720 -> #270426 via GUI; persists without a save command", "2026-12-01"),
    ("Switch type", "Z X C V B -> type 5 (4.0 mm), L and ' -> type 3 (3.4 mm) in config sessions; persists; full press reads 4.00 / 3.40 mm after calibration", "2026-12-01"),
    ("Actuation, rapid trigger, deadzone", "single-key and bulk 70-position writes; only intended values change, empty slots kept; persist; bulk restore exact", "2026-12-01"),
    ("Calibration", "full-board calibration from the GUI wizard; flags set, depths correct per switch type", "2026-12-01"),
];
