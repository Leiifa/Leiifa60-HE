//! Lighting (the "Lighting Setting" tab of the official web driver).
//!
//! Everything here mirrors what the web driver's `DuckBread` controller does
//! for the MAD60 HE V2 (USB PID 0x1122, "MAD60 HE V2 Ultra"):
//!
//! * `getLightInfo` / `setLightInfo`: effect, speed, colour, brightness.
//!   Sent as VIA `0x08` (get) / `0x07` (set) with channel byte `0x41`,
//!   **not** on the `0x96` vendor channel.
//! * `getCustomLamplight` / `setCustomLamplight` / `setCustomLamplightOne`:
//!   per-key colours for the "Custom" effect. Get uses `0x08 0x45`, set uses
//!   `0x07 0x42`. Eight keys per packet, three bytes (R, G, B) per key.
//! * `saveCustomLamplight`: vendor `0x03 0x96 0x12`, then a short wait.
//! * `getBoxLightInfo` / `setBoxLightInfo`: vendor sub `0x21`. The web app
//!   reads it on load for every DuckBread keyboard, but only shows the
//!   "Box lamp" controls for models that have one. The MAD60 HE V2 does not,
//!   so [`set_box_light`] refuses to run.
//!
//! The light-related keycodes for the keymap ("Light Effect" group) are listed
//! in [`LIGHT_KEYCODES`].

use crate::device::{Keyboard, Report};
use crate::proto::{self, COLS, ROWS};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr, thread::sleep, time::Duration};

// ---------------------------------------------------------------------------
// Wire constants
// ---------------------------------------------------------------------------

/// VIA `id_custom_set_value` / `id_lighting_set_value` (both 0x07).
const CMD_LIGHT_SET: u8 = 0x07;
/// VIA `id_custom_get_value` / `id_lighting_get_value` (both 0x08).
const CMD_LIGHT_GET: u8 = 0x08;

/// Channel byte for the global effect settings (`Bu.lightInfo`).
pub const CH_LIGHT_INFO: u8 = 0x41;
/// Channel byte for writing per-key colours (`Bu.setCustomLamplight`).
pub const CH_SET_CUSTOM: u8 = 0x42;
/// Channel byte for reading per-key colours (`Bu.getCustomLamplight`).
pub const CH_GET_CUSTOM: u8 = 0x45;
/// Vendor sub-command that stores the per-key colours (`Bu.saveLamplight`).
pub const SUB_SAVE_CUSTOM: u8 = 0x12;
/// Vendor sub-command for the case/side light (`Bu.boxLight`).
pub const SUB_BOX_LIGHT: u8 = 0x21;
/// Vendor sub-command for the keyboard feature flags (`Bu.feature`).
pub const SUB_FEATURE: u8 = 0x11;

/// Keys per custom-colour packet. The web driver always sends/asks for 8.
pub const CUSTOM_KEYS_PER_PACKET: usize = 8;
/// Packets per matrix row: ceil(14 / 8) = 2.
const CUSTOM_CHUNKS_PER_ROW: usize = COLS.div_ceil(CUSTOM_KEYS_PER_PACKET);

/// Wait after the save command, as in `DuckBread.saveCustomLamplight` (100 ms).
const SAVE_DELAY_DRIVER: Duration = Duration::from_millis(100);
/// Extra wait the Lighting page adds after saving before it re-enables the button.
const SAVE_DELAY_PAGE: Duration = Duration::from_millis(500);

// ---------------------------------------------------------------------------
// Ranges (from the web app's effect table for this model)
// ---------------------------------------------------------------------------

/// Lowest brightness the web app's slider allows (raw).
pub const BRIGHTNESS_MIN: u8 = 1;
/// Highest brightness for this model (raw). The effect table says 100, but the
/// page replaces it with a per-name cap; "MAD60 HE V2 Ultra" is not in that
/// list, so the default cap of 200 applies. The slider shows raw/200 as %.
pub const BRIGHTNESS_MAX: u8 = 200;
/// The page warns at 60 % and above (raw 119+): "Brightness above 60 % can cause
/// unstable behaviour such as missed key presses. Set it with care."
pub const BRIGHTNESS_WARN_PERCENT: u8 = 60;
/// Slowest effect speed the web app allows (raw).
pub const SPEED_MIN: u8 = 1;
/// Fastest effect speed the web app allows (raw). The page shows raw/255 as %.
pub const SPEED_MAX: u8 = 255;

/// The MAD60 HE V2 has no case ("box") light. The web app only shows box-light
/// controls for models whose table entry has `extraLightItems`
/// (MAD LIGHT 60HE/68HE, NANO68 (LL), NANO68 Pro(LL), MAD SMART).
pub const HAS_BOX_LIGHT: bool = false;

/// Raw brightness to the percentage the web app shows: `ceil(raw / 200 * 100)`.
pub fn brightness_percent(raw: u8) -> u8 {
    (raw as u32 * 100).div_ceil(BRIGHTNESS_MAX as u32) as u8
}
/// Percentage (1-100) to the smallest raw brightness that shows as that percentage.
pub fn brightness_from_percent(pct: u8) -> Result<u8> {
    if !(1..=100).contains(&pct) {
        bail!("brightness must be 1-100 %");
    }
    // smallest raw with ceil(raw*100/200) >= pct  ->  raw = 2*pct - 1
    Ok((2 * pct as u32 - 1) as u8)
}
/// Raw speed to the percentage the web app shows: `ceil(raw / 255 * 100)`.
pub fn speed_percent(raw: u8) -> u8 {
    (raw as u32 * 100).div_ceil(SPEED_MAX as u32) as u8
}
/// Percentage (1-100) to a raw speed that reads back as that percentage.
pub fn speed_from_percent(pct: u8) -> Result<u8> {
    if !(1..=100).contains(&pct) {
        bail!("speed must be 1-100 %");
    }
    if pct == 100 {
        return Ok(SPEED_MAX);
    }
    Ok(((SPEED_MAX as u32 * (pct as u32 - 1)) / 100 + 1) as u8)
}

// ---------------------------------------------------------------------------
// Colour
// ---------------------------------------------------------------------------

/// One RGB colour, 0-255 per channel. Serialised as `"#rrggbb"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    fn bytes(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }
    /// Lift a non-black colour so its brightest channel is 255, keeping the
    /// same hue and saturation. Useful for displaying colours read back from
    /// [`get_light_info`], which the firmware scales down through
    /// [`CIE1931_CURVE`] at the current brightness (e.g. white at 59 % reads
    /// back as `#272727`).
    pub fn full_value(self) -> Rgb {
        let m = self.r.max(self.g).max(self.b);
        if m == 0 || m == 255 {
            return self;
        }
        let scale = |ch: u8| ((ch as u32 * 255 + (m as u32 / 2)) / m as u32).min(255) as u8;
        Rgb::new(scale(self.r), scale(self.g), scale(self.b))
    }
}

// ---------------------------------------------------------------------------
// Firmware RGB <-> HSV + CIE 1931 read-back math (stock HE 1.01, AT32F405)
// ---------------------------------------------------------------------------

/// The 256-entry CIE 1931 brightness table compiled into stock HE 1.01 at
/// `0x08022650` (standard QMK `CIE1931_CURVE`). Both `GET 0x08 0x41` (global
/// backlight) and `GET 0x08 0x45` (custom per-key colours) pass stored HSV
/// value through this table when converting back to RGB.
pub const CIE1931_CURVE: [u8; 256] = [
      0,   1,   1,   1,   1,   1,   1,   1,   1,   1,   2,   2,   2,   2,   2,   2,
      2,   2,   2,   3,   3,   3,   3,   3,   3,   3,   3,   4,   4,   4,   4,   4,
      4,   4,   5,   5,   5,   5,   5,   6,   6,   6,   6,   6,   7,   7,   7,   7,
      7,   8,   8,   8,   8,   9,   9,   9,   9,  10,  10,  10,  11,  11,  11,  12,
     12,  12,  13,  13,  13,  14,  14,  14,  15,  15,  15,  16,  16,  17,  17,  17,
     18,  18,  19,  19,  20,  20,  21,  21,  22,  22,  23,  23,  24,  24,  25,  25,
     26,  26,  27,  27,  28,  29,  29,  30,  30,  31,  32,  32,  33,  34,  34,  35,
     36,  36,  37,  38,  38,  39,  40,  41,  41,  42,  43,  44,  45,  45,  46,  47,
     48,  49,  50,  50,  51,  52,  53,  54,  55,  56,  57,  58,  59,  60,  61,  62,
     63,  64,  65,  66,  67,  68,  69,  70,  71,  72,  73,  74,  76,  77,  78,  79,
     80,  81,  83,  84,  85,  86,  88,  89,  90,  91,  93,  94,  95,  97,  98, 100,
    101, 102, 104, 105, 107, 108, 109, 111, 112, 114, 115, 117, 119, 120, 122, 123,
    125, 126, 128, 130, 131, 133, 135, 136, 138, 140, 142, 143, 145, 147, 149, 150,
    152, 154, 156, 158, 160, 162, 163, 165, 167, 169, 171, 173, 175, 177, 179, 181,
    183, 186, 188, 190, 192, 194, 196, 198, 201, 203, 205, 207, 209, 212, 214, 216,
    219, 221, 223, 226, 228, 231, 233, 235, 238, 240, 243, 245, 248, 250, 253, 255,
];

/// Exact integer `rgb_to_hsv` executed by stock HE 1.01 (`0x08019F2A`).
pub fn firmware_rgb_to_hsv(c: Rgb) -> (u8, u8, u8) {
    let (r, g, b) = (c.r as i32, c.g as i32, c.b as i32);
    let mn = r.min(g).min(b);
    let mx = r.max(g).max(b);
    if mx == 0 {
        return (0, 0, 0);
    }
    let delta = mx - mn;
    let s = ((delta * 255) / mx) as u8;
    if s == 0 {
        return (0, 0, mx as u8);
    }
    let h = if r == mx {
        (43 * (g - b)) / delta
    } else if g == mx {
        (43 * (b - r)) / delta + 85
    } else {
        (43 * (r - g)) / delta - 85
    };
    (h as u8, s, mx as u8)
}

/// Exact integer `hsv_to_rgb(hsv, use_cie1931 = true)` executed by stock
/// HE 1.01 (`0x08019E48` via `0x08019F20`).
pub fn firmware_hsv_to_rgb(h: u8, s: u8, v: u8) -> Rgb {
    let v = CIE1931_CURVE[v as usize] as u32;
    if s == 0 {
        let vc = v as u8;
        return Rgb::new(vc, vc, vc);
    }
    let h32 = h as u32;
    let s32 = s as u32;
    let region = (h32 * 6) / 255;
    let rem = (h32 * 6 - region * 255) & 0xff;
    let p = (((255 - s32) * v) >> 8) as u8;
    let q = (((255 - ((s32 * rem) >> 8)) * v) >> 8) as u8;
    let t = (((255 - ((s32 * (255 - rem)) >> 8)) * v) >> 8) as u8;
    let vu = v as u8;
    match region {
        0 | 6 => Rgb::new(vu, t, p),
        1 => Rgb::new(q, vu, p),
        2 => Rgb::new(p, vu, t),
        3 => Rgb::new(p, q, vu),
        4 => Rgb::new(t, p, vu),
        _ => Rgb::new(vu, p, q),
    }
}

/// What `GET 0x08 0x45` reads back after `SET 0x07 0x42` writes `c` to a real
/// key: `rgb_to_hsv(c)` stored in RAM, converted back via [`CIE1931_CURVE`].
pub fn expected_custom_color(c: Rgb) -> Rgb {
    let (h, s, v) = firmware_rgb_to_hsv(c);
    firmware_hsv_to_rgb(h, s, v)
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl FromStr for Rgb {
    type Err = anyhow::Error;
    /// Accepts `#rrggbb`, `rrggbb` or `r,g,b`.
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim();
        if let Some((r, rest)) = s.split_once(',') {
            let (g, b) = rest
                .split_once(',')
                .ok_or_else(|| anyhow::anyhow!("colour must be #rrggbb or r,g,b"))?;
            return Ok(Rgb::new(r.trim().parse()?, g.trim().parse()?, b.trim().parse()?));
        }
        let h = s.strip_prefix('#').unwrap_or(s);
        if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
            bail!("colour must be #rrggbb or r,g,b, got {s:?}");
        }
        let v = u32::from_str_radix(h, 16)?;
        Ok(Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

impl TryFrom<String> for Rgb {
    type Error = anyhow::Error;
    fn try_from(s: String) -> Result<Self> {
        s.parse()
    }
}
impl From<Rgb> for String {
    fn from(c: Rgb) -> String {
        c.to_string()
    }
}

/// The ten quick-pick colours shown next to the colour wheel ("Default Color").
pub const PRESET_COLORS: [Rgb; 10] = [
    Rgb::new(0xd9, 0x1a, 0xd9),
    Rgb::new(0xf5, 0x31, 0x9d),
    Rgb::new(0xf7, 0x69, 0x65),
    Rgb::new(0xff, 0x7d, 0x00),
    Rgb::new(0xf7, 0xba, 0x1e),
    Rgb::new(0xfa, 0xdc, 0x19),
    Rgb::new(0x9f, 0xdb, 0x1d),
    Rgb::new(0x00, 0xb4, 0x2a),
    Rgb::new(0x3c, 0x7e, 0xff),
    Rgb::new(0x72, 0x2e, 0xd1),
];

// ---------------------------------------------------------------------------
// Effects
// ---------------------------------------------------------------------------

/// Backlight effect. These are the 21 effects the web app offers for this
/// model, with the firmware's effect numbers. Other numbers may exist in the
/// firmware but the web app never sends them, so this tool refuses them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// 0 - lights off ("Close").
    Off,
    /// 1 - your own colour per key ("Customization").
    Custom,
    /// 2 - every key one steady colour ("Monochromatic Constant Brightness").
    Solid,
    /// 3 - letter keys in your colour, modifier keys in a shifted hue ("Focus").
    Focus,
    /// 4 - still rainbow running top to bottom ("Rainbow static decreasing up and down").
    GradientUpDown,
    /// 5 - still rainbow running left to right ("Rainbow static decreasing left and right").
    GradientLeftRight,
    /// 6 - one colour fading in and out ("Monochromatic Breathing").
    Breathing,
    /// 7 - a pale band sweeps across the board ("Ribbon fluttering1").
    BandWhite,
    /// 8 - a bright band sweeps across a dim board ("Ribbon fluttering2").
    BandBright,
    /// 9 - a pale band spins around the centre ("Rotating Belt1").
    PinwheelWhite,
    /// 11 - a pale spiral spins out from the centre ("Rotating Belt2").
    SpiralWhite,
    /// 13 - whole board cycles through the rainbow together ("Spectrum Cycle").
    RainbowCycle,
    /// 19 - rainbow pinwheel spinning around the centre ("Colorful Swirls1").
    RainbowPinwheel,
    /// 23 - two rainbow pinwheels spinning ("Colorful Swirls2").
    RainbowPinwheels,
    /// 25 - random keys light up in random colours ("Christmas").
    Christmas,
    /// 26 - whole board drifts back and forth around your hue ("Spectrum Breathing").
    HueBreathing,
    /// 28 - waves of nearby hues roll across the board ("Spectrum Floating").
    HueWave,
    /// 30 - green "Matrix" rain falling down the columns ("Digital Rain").
    DigitalRain,
    /// 31 - board dark, keys you press light up and fade ("Monochromatic Lighting Up").
    Reactive,
    /// 36 - pressing a key lights its row and column ("Crucifix").
    ReactiveCross,
    /// 39 - rainbow ripple spreads out from each key you press ("Fingertip Rainbow").
    FingertipRainbow,
    /// Any other firmware number (read back from the keyboard, never sent).
    Other(u8),
}

/// One row of the effect table.
pub struct EffectInfo {
    pub effect: Effect,
    /// Firmware effect number.
    pub id: u8,
    /// Plain-English name (matches docs/lighting.md).
    pub plain_name: &'static str,
    /// Label the web app shows (its English).
    pub web_label: &'static str,
    /// Label in the web app's Chinese translation.
    pub chinese: &'static str,
    /// Plain description of what it looks like.
    pub looks_like: &'static str,
    /// Colour picker is shown for this effect.
    pub uses_color: bool,
    /// Speed slider is shown for this effect.
    pub uses_speed: bool,
    /// Brightness slider is shown for this effect.
    pub uses_brightness: bool,
}

macro_rules! fx {
    ($e:ident, $id:expr, $plain:expr, $web:expr, $zh:expr, $desc:expr, $c:expr, $s:expr, $b:expr) => {
        EffectInfo {
            effect: Effect::$e,
            id: $id,
            plain_name: $plain,
            web_label: $web,
            chinese: $zh,
            looks_like: $desc,
            uses_color: $c,
            uses_speed: $s,
            uses_brightness: $b,
        }
    };
}

/// The web app's effect list for this model, in its order. Colour/speed flags
/// are the web app's `adjustable` entries. The "looks like" text is inferred:
/// the numbers line up one-for-one with QMK's RGB Matrix effect list, so each
/// description is the matching QMK effect.
pub const EFFECTS: &[EffectInfo] = &[
    fx!(Off, 0x00, "Off", "Close", "关闭", "All lights off.", false, false, false),
    fx!(Custom, 0x01, "Custom", "Customization", "自定义", "Each key shows the colour you painted on it.", true, false, true),
    fx!(Solid, 0x02, "Solid colour", "Monochromatic Constant Brightness", "单色常亮", "Every key lit in one steady colour.", true, false, true),
    fx!(Focus, 0x03, "Focus", "Focus", "专注", "Letter keys in your colour, modifier keys in a shifted hue.", true, false, true),
    fx!(GradientUpDown, 0x04, "Rainbow, top to bottom", "Rainbow static decreasing up and down", "彩虹静态上下递减", "Still rainbow from the top row to the bottom row, starting at your colour.", true, false, true),
    fx!(GradientLeftRight, 0x05, "Rainbow, left to right", "Rainbow static decreasing left and right", "彩虹静态左右递减", "Still rainbow from left to right, starting at your colour.", true, false, true),
    fx!(Breathing, 0x06, "Breathing", "Monochromatic Breathing", "单色呼吸", "The whole board fades in and out in one colour.", true, true, true),
    fx!(BandWhite, 0x07, "Pale band sweep", "Ribbon fluttering1", "彩带飘动1", "A band that washes your colour out to white sweeps left to right.", true, true, true),
    fx!(BandBright, 0x08, "Bright band sweep", "Ribbon fluttering2", "彩带飘动2", "A bright band of your colour sweeps left to right over a dim board.", true, true, true),
    fx!(PinwheelWhite, 0x09, "Spinning band", "Rotating Belt1", "旋转飘带1", "A pale band spins around the centre like a clock hand.", true, true, true),
    fx!(SpiralWhite, 0x0b, "Spinning spiral", "Rotating Belt2", "旋转飘带2", "A pale spiral spins outward from the centre.", true, true, true),
    fx!(RainbowCycle, 0x0d, "Rainbow cycle", "Spectrum Cycle", "光谱循环", "All keys change colour together through the rainbow.", false, true, true),
    fx!(RainbowPinwheel, 0x13, "Rainbow wheel", "Colorful Swirls1", "彩色漩涡1", "A rainbow wheel spins around the centre of the board.", false, true, true),
    fx!(RainbowPinwheels, 0x17, "Two rainbow wheels", "Colorful Swirls2", "彩色漩涡2", "Two rainbow wheels spin on the left and right halves.", false, true, true),
    fx!(Christmas, 0x19, "Fairy lights", "Christmas", "圣诞", "Random keys light up in random colours, like fairy lights.", false, false, true),
    fx!(HueBreathing, 0x1a, "Hue breathing", "Spectrum Breathing", "光谱呼吸", "The whole board slowly shifts to nearby hues and back.", true, true, true),
    fx!(HueWave, 0x1c, "Hue wave", "Spectrum Floating", "光谱飘动", "Waves of hues close to your colour roll across the board.", true, true, true),
    fx!(DigitalRain, 0x1e, "Digital rain", "Digital Rain", "数字雨", "Green drops fall down the columns, like the Matrix titles.", false, false, true),
    fx!(Reactive, 0x1f, "Light on press", "Monochromatic Lighting Up", "单点亮", "Board stays dark; each key you press lights up and fades.", true, true, true),
    fx!(ReactiveCross, 0x24, "Cross on press", "Crucifix", "十字架", "Pressing a key sends light along its row and column.", true, true, true),
    fx!(FingertipRainbow, 0x27, "Rainbow ripple", "Fingertip Rainbow", "指尖彩虹", "A rainbow ripple spreads out from each key you press.", false, true, true),
];

impl Effect {
    /// Firmware effect number.
    pub fn id(self) -> u8 {
        match self {
            Effect::Other(n) => n,
            e => EFFECTS.iter().find(|i| i.effect == e).map(|i| i.id).unwrap_or(0),
        }
    }
    /// Effect for a firmware number; unlisted numbers become [`Effect::Other`].
    pub fn from_id(id: u8) -> Effect {
        EFFECTS.iter().find(|i| i.id == id).map(|i| i.effect).unwrap_or(Effect::Other(id))
    }
    /// Table row, or `None` for [`Effect::Other`].
    pub fn info(self) -> Option<&'static EffectInfo> {
        EFFECTS.iter().find(|i| i.effect == self)
    }
    /// Plain-English name, or `"Effect <id>"` for an unlisted firmware number.
    pub fn plain_name(self) -> String {
        match self.info() {
            Some(i) => i.plain_name.to_string(),
            None => format!("Effect {}", self.id()),
        }
    }
}

impl FromStr for Effect {
    type Err = anyhow::Error;
    /// Accepts the snake_case name (e.g. `digital_rain`) or the number.
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim();
        let n = if let Some(h) = s.strip_prefix("0x") { u8::from_str_radix(h, 16).ok() } else { s.parse::<u8>().ok() };
        if let Some(n) = n {
            return Ok(Effect::from_id(n));
        }
        let want = s.to_ascii_lowercase().replace(['-', ' '], "_");
        for i in EFFECTS {
            let name = serde_json::to_value(i.effect).ok().and_then(|v| v.as_str().map(str::to_owned));
            if name.as_deref() == Some(want.as_str()) {
                return Ok(i.effect);
            }
        }
        bail!("unknown effect {s:?}")
    }
}

// ---------------------------------------------------------------------------
// Global effect settings (lightInfo, channel 0x41)
// ---------------------------------------------------------------------------

/// The backlight settings that apply to the whole board.
///
/// Reply/request layout (32 bytes):
/// `[0]` 0x08 get / 0x07 set, `[1]` 0x41, `[2]` effect, `[3]` unused (web app
/// ignores it and writes 0), `[4]` speed, `[5..8]` R G B, `[8]` brightness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightInfo {
    pub effect: Effect,
    /// Raw 1-255; higher is faster. Only some effects use it.
    pub speed: u8,
    /// Main colour. Only some effects use it.
    pub color: Rgb,
    /// Raw 1-200 (web app shows raw/200 as %).
    pub brightness: u8,
}

impl LightInfo {
    fn parse(r: &Report) -> Self {
        LightInfo {
            effect: Effect::from_id(r[2]),
            speed: r[4],
            color: Rgb::new(r[5], r[6], r[7]),
            brightness: r[8],
        }
    }
    /// Check the values against what the web app would let you pick.
    pub fn validate(&self) -> Result<()> {
        if self.effect.info().is_none() {
            bail!("effect {} is not one the web app offers for this keyboard", self.effect.id());
        }
        if self.brightness > BRIGHTNESS_MAX {
            bail!("brightness {} is above the maximum {BRIGHTNESS_MAX}", self.brightness);
        }
        Ok(())
    }

    /// What `GET 0x08 0x41` reads back after `SET 0x07 0x41` writes `self`.
    ///
    /// Stock HE 1.01 (`0x0801C156` / `0x0801BF8E`) does not store raw RGB bytes:
    /// * It converts `self.color` to `(H, S, _)` via [`firmware_rgb_to_hsv`],
    ///   discards RGB value, and stores `(H, S, min(brightness, 200))` in QMK's
    ///   `rgb_matrix_config`.
    /// * On read-back it converts `(H, S, V)` back to RGB via
    ///   [`firmware_hsv_to_rgb`], which passes `V` through [`CIE1931_CURVE`].
    ///   For example, white `#ffffff` at brightness 117 (59 %) reads back as
    ///   `#272727` (`CIE1931_CURVE[117] == 0x27`).
    /// * When `self.effect == Effect::Off`, the firmware calls
    ///   `rgb_matrix_disable()` before `rgb_matrix_sethsv()`, which returns
    ///   early while disabled — so `color` and `brightness` stay whatever
    ///   `prev` held (only `effect` and `speed` update).
    pub fn expected_readback(&self, prev: Option<&LightInfo>) -> LightInfo {
        if self.effect == Effect::Off
            && let Some(p) = prev
        {
            return LightInfo { effect: Effect::Off, speed: self.speed, color: p.color, brightness: p.brightness };
        }
        let (h, s, _) = firmware_rgb_to_hsv(self.color);
        let v = self.brightness.min(BRIGHTNESS_MAX);
        LightInfo { effect: self.effect, speed: self.speed, color: firmware_hsv_to_rgb(h, s, v), brightness: v }
    }
}

/// Read the backlight settings. Pure read; the web app sends this on load.
pub fn get_light_info(kb: &mut Keyboard) -> Result<LightInfo> {
    let r = kb.xfer(&[CMD_LIGHT_GET, CH_LIGHT_INFO])?;
    Ok(LightInfo::parse(&r))
}

/// Write the backlight settings (one packet; no separate save command - the
/// web app never sends one for these).
pub fn set_light_info(kb: &mut Keyboard, li: &LightInfo) -> Result<()> {
    li.validate()?;
    let c = li.color.bytes();
    kb.xfer(&[CMD_LIGHT_SET, CH_LIGHT_INFO, li.effect.id(), 0, li.speed, c[0], c[1], c[2], li.brightness])?;
    Ok(())
}

/// Change only the effect (read, modify, write - like the web app, which
/// writes the full block every time).
pub fn set_effect(kb: &mut Keyboard, effect: Effect) -> Result<()> {
    let mut li = get_light_info(kb)?;
    li.effect = effect;
    set_light_info(kb, &li)
}

/// Change only the brightness (raw 1-200).
pub fn set_brightness(kb: &mut Keyboard, raw: u8) -> Result<()> {
    if !(BRIGHTNESS_MIN..=BRIGHTNESS_MAX).contains(&raw) {
        bail!("brightness must be {BRIGHTNESS_MIN}-{BRIGHTNESS_MAX} (raw)");
    }
    let mut li = get_light_info(kb)?;
    li.brightness = raw;
    set_light_info(kb, &li)
}

/// Change only the speed (raw 1-255).
pub fn set_speed(kb: &mut Keyboard, raw: u8) -> Result<()> {
    if raw < SPEED_MIN {
        bail!("speed must be {SPEED_MIN}-{SPEED_MAX}");
    }
    let mut li = get_light_info(kb)?;
    li.speed = raw;
    set_light_info(kb, &li)
}

/// Change only the main colour.
pub fn set_color(kb: &mut Keyboard, color: Rgb) -> Result<()> {
    let mut li = get_light_info(kb)?;
    li.color = color;
    set_light_info(kb, &li)
}

// ---------------------------------------------------------------------------
// Per-key colours for the Custom effect (0x45 get, 0x42 set, 0x12 save)
// ---------------------------------------------------------------------------

/// Per-key colours, indexed `[row][col]` on the 5 x 14 matrix. Positions with
/// no key (2,12 3,0 3,2 4,3 4,4 4,5 4,7 4,8 4,13) are kept but unused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomColors {
    pub rows: Vec<Vec<Rgb>>,
}

impl CustomColors {
    /// Every key the same colour.
    pub fn filled(c: Rgb) -> Self {
        CustomColors { rows: vec![vec![c; COLS]; ROWS] }
    }
    pub fn validate(&self) -> Result<()> {
        if self.rows.len() != ROWS || self.rows.iter().any(|r| r.len() != COLS) {
            bail!("custom colours must be {ROWS} rows of {COLS} colours");
        }
        Ok(())
    }
}

/// Read all per-key colours: 5 rows x 2 packets, 8 keys asked per packet
/// (the second packet of each row asks for columns 8-15; 14 and 15 do not
/// exist and are dropped). Pure read; the web app sends this on load.
pub fn get_custom_colors(kb: &mut Keyboard) -> Result<CustomColors> {
    let mut rows = Vec::with_capacity(ROWS);
    for row in 0..ROWS {
        let mut line = Vec::with_capacity(COLS);
        for chunk in 0..CUSTOM_CHUNKS_PER_ROW {
            let col = chunk * CUSTOM_KEYS_PER_PACKET;
            let r = kb.xfer(&[CMD_LIGHT_GET, CH_GET_CUSTOM, row as u8, col as u8, CUSTOM_KEYS_PER_PACKET as u8])?;
            // The web app trusts the echoed count at [4]; never read past one packet.
            let n = (r[4] as usize).min(CUSTOM_KEYS_PER_PACKET);
            for i in 0..CUSTOM_KEYS_PER_PACKET.min(COLS - col) {
                line.push(if i < n { Rgb::new(r[5 + 3 * i], r[6 + 3 * i], r[7 + 3 * i]) } else { Rgb::BLACK });
            }
        }
        rows.push(line);
    }
    Ok(CustomColors { rows })
}

/// Write all per-key colours (10 packets). Shows immediately when the Custom
/// effect is active. Call [`save_custom_colors`] to keep them, as the web
/// app's "Save" button does.
pub fn set_custom_colors(kb: &mut Keyboard, colors: &CustomColors) -> Result<()> {
    colors.validate()?;
    for (row, line) in colors.rows.iter().enumerate() {
        for chunk in 0..CUSTOM_CHUNKS_PER_ROW {
            let col = chunk * CUSTOM_KEYS_PER_PACKET;
            // Count byte is always 8, as in the web driver; missing columns are zero.
            let mut req = vec![CMD_LIGHT_SET, CH_SET_CUSTOM, row as u8, col as u8, CUSTOM_KEYS_PER_PACKET as u8];
            for c in line.iter().skip(col).take(CUSTOM_KEYS_PER_PACKET) {
                req.extend_from_slice(&c.bytes());
            }
            req.resize(5 + 3 * CUSTOM_KEYS_PER_PACKET, 0);
            kb.xfer(&req)?;
        }
    }
    Ok(())
}

/// Set one key's custom colour (`setCustomLamplightOne`, count = 1). The
/// driver has this call but the web page itself always rewrites the whole
/// board instead. Not saved until [`save_custom_colors`].
pub fn set_custom_color(kb: &mut Keyboard, row: u8, col: u8, c: Rgb) -> Result<()> {
    check_pos(row, col)?;
    kb.xfer(&[CMD_LIGHT_SET, CH_SET_CUSTOM, row, col, 1, c.r, c.g, c.b])?;
    Ok(())
}

/// Store the custom colours in the keyboard's memory (`0x03 0x96 0x12`).
/// Waits 100 ms like the driver, plus the 500 ms the page waits after it.
pub fn save_custom_colors(kb: &mut Keyboard) -> Result<()> {
    proto::custom(kb, false, SUB_SAVE_CUSTOM, &[])?;
    sleep(SAVE_DELAY_DRIVER);
    sleep(SAVE_DELAY_PAGE);
    Ok(())
}

fn check_pos(row: u8, col: u8) -> Result<()> {
    if row as usize >= ROWS || col as usize >= COLS {
        bail!("key position must be row 0-{} and column 0-{}", ROWS - 1, COLS - 1);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Box (case/side) light, vendor sub 0x21 - not present on this model
// ---------------------------------------------------------------------------

/// Box-light effects used by models that have one (table `Pt` in the web app).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxEffect {
    /// 0 "Blackout effect"
    Off,
    /// 1 "Wavy"
    Wave,
    /// 2 "Spectrum Cycle"
    RainbowCycle,
    /// 3 "Steady light"
    Solid,
    /// 4 "Breath"
    Breathing,
    /// Any other value read back.
    Other(u8),
}

impl BoxEffect {
    pub fn id(self) -> u8 {
        match self {
            BoxEffect::Off => 0,
            BoxEffect::Wave => 1,
            BoxEffect::RainbowCycle => 2,
            BoxEffect::Solid => 3,
            BoxEffect::Breathing => 4,
            BoxEffect::Other(n) => n,
        }
    }
    pub fn from_id(n: u8) -> Self {
        match n {
            0 => BoxEffect::Off,
            1 => BoxEffect::Wave,
            2 => BoxEffect::RainbowCycle,
            3 => BoxEffect::Solid,
            4 => BoxEffect::Breathing,
            n => BoxEffect::Other(n),
        }
    }
}

/// Box-light brightness range on models that have one (0-160).
pub const BOX_BRIGHTNESS_MAX: u8 = 160;
/// Box-light speed range on models that have one (0-40).
pub const BOX_SPEED_MAX: u8 = 40;

/// Case/side light settings. Reply layout: `[3]` mode, `[4]` full-colour
/// (rainbow) flag, `[5]` brightness, `[6]` speed, `[7..10]` R G B.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxLight {
    pub mode: BoxEffect,
    /// 1 = rainbow colours instead of `color`.
    pub colorful: bool,
    pub brightness: u8,
    pub speed: u8,
    pub color: Rgb,
}

/// Read the box-light block. The web app sends this read on load for every
/// DuckBread keyboard, including this one, so it is a safe read; on the
/// MAD60 HE V2 the values mean nothing because there is no box light.
pub fn get_box_light(kb: &mut Keyboard) -> Result<BoxLight> {
    let r = proto::custom(kb, true, SUB_BOX_LIGHT, &[])?;
    Ok(BoxLight {
        mode: BoxEffect::from_id(r[3]),
        colorful: r[4] != 0,
        brightness: r[5],
        speed: r[6],
        color: Rgb::new(r[7], r[8], r[9]),
    })
}

/// Write the box-light block. Refused on this model: the web app never sends
/// it for the MAD60 HE V2 (see [`HAS_BOX_LIGHT`]).
pub fn set_box_light(kb: &mut Keyboard, b: &BoxLight) -> Result<()> {
    if !HAS_BOX_LIGHT {
        bail!("the MAD60 HE V2 has no box light; the official app never sends this write");
    }
    if b.brightness > BOX_BRIGHTNESS_MAX || b.speed > BOX_SPEED_MAX {
        bail!("box light brightness 0-{BOX_BRIGHTNESS_MAX}, speed 0-{BOX_SPEED_MAX}");
    }
    let c = b.color.bytes();
    proto::custom(kb, false, SUB_BOX_LIGHT, &[b.mode.id(), b.colorful as u8, b.brightness, b.speed, c[0], c[1], c[2]])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Lighting lock flag (feature block, vendor sub 0x11, byte 3)
// ---------------------------------------------------------------------------

/// `true` when the keyboard reports `rgbArea = 1` in its feature block. The
/// web app then greys out the whole Lighting page. The web app never writes
/// this flag from the Lighting page; its exact meaning is not documented.
/// Pure read; the web app sends it on load ("feature").
pub fn get_lighting_locked(kb: &mut Keyboard) -> Result<bool> {
    let r = proto::custom(kb, true, SUB_FEATURE, &[])?;
    Ok(r[3] == 1)
}

// ---------------------------------------------------------------------------
// Light keycodes (keymap "Light Effect" group)
// ---------------------------------------------------------------------------

/// A keycode you can put on a key to change the lighting from the keyboard.
pub struct LightKeycode {
    /// 16-bit keycode as stored in the keymap (class 0x78, id in low byte).
    pub code: u16,
    /// Label in the web app.
    pub web_label: &'static str,
    /// What the key does.
    pub does: &'static str,
}

/// The "Light Effect" keycodes the web app offers for this model. (Side-light
/// keys 0x7E1A-0x7E21 are offered only for NANO 68 / NANO 68 Pro.)
pub const LIGHT_KEYCODES: &[LightKeycode] = &[
    LightKeycode { code: 0x7820, web_label: "RGB Toggle", does: "Turn the backlight on or off" },
    LightKeycode { code: 0x7821, web_label: "RGB Mode +", does: "Next effect" },
    LightKeycode { code: 0x7822, web_label: "RGB Mode -", does: "Previous effect" },
    LightKeycode { code: 0x7823, web_label: "Hue +", does: "Shift the colour one step around the colour wheel" },
    LightKeycode { code: 0x7824, web_label: "Hue -", does: "Shift the colour one step back around the colour wheel" },
    LightKeycode { code: 0x7827, web_label: "Bright +", does: "Brighter" },
    LightKeycode { code: 0x7828, web_label: "Bright -", does: "Dimmer" },
    LightKeycode { code: 0x7829, web_label: "Effect +", does: "Faster effect" },
    LightKeycode { code: 0x782A, web_label: "Effect -", does: "Slower effect" },
];

// ---------------------------------------------------------------------------
// Snapshot for backup/restore
// ---------------------------------------------------------------------------

/// Everything on the Lighting page, as the web app saves it in a profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lighting {
    pub light_info: LightInfo,
    pub custom_colors: CustomColors,
}

/// Read the whole Lighting page (12 pure reads, all sent by the web app on load).
pub fn get_lighting(kb: &mut Keyboard) -> Result<Lighting> {
    Ok(Lighting { light_info: get_light_info(kb)?, custom_colors: get_custom_colors(kb)? })
}

/// Write the whole Lighting page in the order the web app applies a profile:
/// effect block, per-key colours, then save (50 ms between steps).
pub fn set_lighting(kb: &mut Keyboard, l: &Lighting) -> Result<()> {
    l.light_info.validate()?;
    l.custom_colors.validate()?;
    set_light_info(kb, &l.light_info)?;
    sleep(Duration::from_millis(50));
    set_custom_colors(kb, &l.custom_colors)?;
    sleep(Duration::from_millis(50));
    save_custom_colors(kb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_round_trip() {
        assert_eq!(brightness_percent(118), 59);
        assert_eq!(brightness_percent(119), 60);
        assert_eq!(brightness_percent(200), 100);
        for p in 1..=100 {
            assert_eq!(brightness_percent(brightness_from_percent(p).unwrap()), p);
            assert_eq!(speed_percent(speed_from_percent(p).unwrap()), p);
        }
        assert!(speed_from_percent(0).is_err());
        assert!(speed_from_percent(101).is_err());
    }

    #[test]
    fn effect_ids() {
        assert_eq!(EFFECTS.len(), 21);
        for i in EFFECTS {
            assert_eq!(Effect::from_id(i.id), i.effect);
            assert_eq!(i.effect.id(), i.id);
        }
        assert_eq!("digital_rain".parse::<Effect>().unwrap(), Effect::DigitalRain);
        assert_eq!("0x27".parse::<Effect>().unwrap(), Effect::FingertipRainbow);
    }

    #[test]
    fn rgb_parse() {
        assert_eq!("#002720".parse::<Rgb>().unwrap(), Rgb::new(0, 0x27, 0x20));
        assert_eq!("0,39,32".parse::<Rgb>().unwrap(), Rgb::new(0, 39, 32));
        assert_eq!(Rgb::new(255, 0, 16).to_string(), "#ff0010");
    }

    #[test]
    fn firmware_readback_matches_real_hardware() {
        let base = |color: Rgb| LightInfo { effect: Effect::Solid, speed: 38, color, brightness: 117 };
        // Real hardware observations at brightness 117 (59 %, CIE1931[117] = 0x27):
        assert_eq!(base(Rgb::new(0xff, 0xff, 0xff)).expected_readback(None).color, Rgb::new(0x27, 0x27, 0x27));
        assert_eq!(base(Rgb::new(0x00, 0xff, 0xd1)).expected_readback(None).color, Rgb::new(0x00, 0x27, 0x20));
        assert_eq!(base(PRESET_COLORS[0]).expected_readback(None).color, Rgb::new(0x27, 0x04, 0x26));
        // Effect::Off disables rgb_matrix before sethsv, so previous color & brightness stay intact.
        let prev = LightInfo { effect: Effect::Solid, speed: 38, color: Rgb::new(0x00, 0x27, 0x20), brightness: 117 };
        let off = LightInfo { effect: Effect::Off, speed: 50, color: Rgb::new(0xff, 0x00, 0x00), brightness: 150 };
        assert_eq!(
            off.expected_readback(Some(&prev)),
            LightInfo { effect: Effect::Off, speed: 50, color: Rgb::new(0x00, 0x27, 0x20), brightness: 117 }
        );
        // full_value lifts CIE-darkened read-backs cleanly for UI display.
        assert_eq!(Rgb::new(0x27, 0x27, 0x27).full_value(), Rgb::new(0xff, 0xff, 0xff));
        assert_eq!(Rgb::new(0x00, 0x27, 0x20).full_value(), Rgb::new(0x00, 0xff, 0xd1));
        assert_eq!(Rgb::BLACK.full_value(), Rgb::BLACK);
        // Custom per-key colours keep their own value channel through CIE1931.
        assert_eq!(expected_custom_color(Rgb::new(0xff, 0xff, 0xff)), Rgb::new(0xff, 0xff, 0xff));
        assert_eq!(expected_custom_color(Rgb::new(117, 117, 117)), Rgb::new(0x27, 0x27, 0x27));
        assert_eq!(expected_custom_color(Rgb::BLACK), Rgb::BLACK);
    }
}
