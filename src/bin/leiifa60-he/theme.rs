//! Colours and fonts. Obsidian-slate precision dark theme with customizable accent
//! colour (defaults to Leiifa amber `#F3D660`), persisted to `%APPDATA%\Leiifa60-HE\accent.txt`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

// 4-tier Obsidian-Slate surface hierarchy
pub const BG: u32 = 0x0d0f13; // deep matte obsidian canvas
pub const RAIL: u32 = 0x0a0c10; // recessed left rail
pub const SURFACE_CHROME: u32 = 0x11141a; // flush sidebar & sticky studio toolbar
pub const PANEL: u32 = 0x151921; // elevated card surface
pub const PANEL_TOP: u32 = 0x11141a; // seamless sticky toolbar chrome
pub const PANEL_HI: u32 = 0x1d222d; // active nav rows, secondary buttons
pub const PANEL_HOVER: u32 = 0x252b38; // tactile hover lift
pub const FIELD: u32 = 0x0e1116; // recessed input wells & segmented tracks

// Hairlines & control tracks
pub const LINE_SUBTLE: u32 = 0x1e232e; // ultra-fine inner dividers
pub const LINE: u32 = 0x272d3a; // crisp 1 px structural hairlines
pub const TRACK: u32 = 0x2a3140; // slider & toggle tracks

// Accent & typography inks (WCAG AA >= 4.5:1 across all target surfaces)
pub const DEFAULT_ACCENT: u32 = 0xf3d660; // Leiifa amber
pub const TEXT: u32 = 0xf2f4f8;
pub const BODY: u32 = 0xbec5d1;
pub const MUTED: u32 = 0x858e9e;
pub const FAINT: u32 = 0x555d6d;

// Semantic status inks & tinted pill surfaces
pub const OK: u32 = 0x4ade80;
pub const OK_BG: u32 = 0x10271c;
pub const OK_BORDER: u32 = 0x1e4b34;
pub const WARN: u32 = 0xf5b841;
pub const WARN_BG: u32 = 0x2a200e;
pub const WARN_BORDER: u32 = 0x58421a;
pub const BAD: u32 = 0xf87171;
pub const BAD_BG: u32 = 0x2c1418;
pub const BAD_BORDER: u32 = 0x5a252d;

pub const FONT: &str = "Segoe UI";
pub const MONO_FONT: &str = "Cascadia Mono";

/// Curated accent colour presets shown in General Settings.
/// Every preset passes WCAG AA (>= 4.5:1) against both `on_accent()` and `PANEL`.
pub const ACCENT_PRESETS: &[(&str, u32)] = &[
    ("Leiifa Amber", 0xf3d660),
    ("Electric Cyan", 0x38bdf8),
    ("Cyber Mint", 0x2dd4bf),
    ("Neon Green", 0x4ade80),
    ("Vivid Violet", 0xc084fc),
    ("Synthwave Pink", 0xf472b6),
    ("Ember Orange", 0xfb923c),
    ("Crimson Red", 0xf87171),
];

static CURRENT_ACCENT: AtomicU32 = AtomicU32::new(DEFAULT_ACCENT);

pub fn accent() -> u32 {
    CURRENT_ACCENT.load(Ordering::Relaxed)
}

/// Focus ring colour for keyboard navigation.
pub fn focus_ring_color() -> u32 {
    accent()
}

/// Slightly lighter tint for primary button hover states.
pub fn accent_hover() -> u32 {
    let c = accent();
    let r = ((c >> 16) & 0xff) as f32;
    let g = ((c >> 8) & 0xff) as f32;
    let b = (c & 0xff) as f32;
    let lift = |v: f32| (v + (255.0 - v) * 0.22).round().clamp(0.0, 255.0) as u32;
    (lift(r) << 16) | (lift(g) << 8) | lift(b)
}

/// Accent colour combined with an 8-bit alpha channel (`0xRRGGBBAA` for `rgba(...)`).
pub fn accent_alpha(alpha: u8) -> u32 {
    (accent() << 8) | (alpha as u32)
}

fn srgb_to_linear(v: u8) -> f64 {
    let s = v as f64 / 255.0;
    if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}

fn relative_luminance(hex: u32) -> f64 {
    let r = srgb_to_linear(((hex >> 16) & 0xff) as u8);
    let g = srgb_to_linear(((hex >> 8) & 0xff) as u8);
    let b = srgb_to_linear((hex & 0xff) as u8);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast_ratio(a: u32, b: u32) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Contrasting text/icon colour drawn on top of `accent()` using exact WCAG 2.1
/// relative luminance contrast ratio (dark ink on bright accents, crisp white on deep accents).
pub fn on_accent() -> u32 {
    let c = accent();
    if contrast_ratio(0x1a1a1a, c) >= contrast_ratio(0xffffff, c) { 0x1a1a1a } else { 0xffffff }
}

fn accent_config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Leiifa60-HE").join("accent.txt"))
}

pub fn load_saved_accent() {
    if let Some(path) = accent_config_path()
        && let Ok(raw) = std::fs::read_to_string(path)
    {
        let clean = raw.trim().trim_start_matches('#');
        if clean.len() == 6
            && let Ok(val) = u32::from_str_radix(clean, 16)
        {
            CURRENT_ACCENT.store(val & 0x00ff_ffff, Ordering::Relaxed);
        }
    }
}

pub fn set_accent(hex: u32) {
    let clean = hex & 0x00ff_ffff;
    CURRENT_ACCENT.store(clean, Ordering::Relaxed);
    if let Some(path) = accent_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, format!("#{clean:06X}\n"));
    }
}

/// Icon files (assets/icons, see its README).
pub mod glyph {
    pub const LEIIFA_MARK: &str = "icons/leiifa-mark.svg";
    pub const KEYBOARD: &str = "icons/keyboard.svg";
    pub const SETTINGS: &str = "icons/settings.svg";
    pub const HELP: &str = "icons/help.svg";
    pub const QUICK: &str = "icons/quick.svg";
    pub const ACTUATION: &str = "icons/actuation.svg";
    pub const RAPID: &str = "icons/rapid.svg";
    pub const LIGHT: &str = "icons/lighting.svg";
    pub const REMAP: &str = "icons/remap.svg";
    pub const ADVANCED: &str = "icons/advanced.svg";
    pub const GENERAL: &str = "icons/general.svg";
    pub const SWITCH: &str = "icons/switch.svg";
    pub const BACKUP: &str = "icons/backup.svg";
    pub const INFO: &str = "icons/info.svg";
    pub const UNDO: &str = "icons/undo.svg";
    pub const REDO: &str = "icons/redo.svg";
    pub const CLOSE: &str = "icons/close.svg";
    pub const CHECK: &str = "icons/check.svg";
    pub const MINUS: &str = "icons/minus.svg";
    pub const COLLAPSE: &str = "icons/sidebar-collapse.svg";
    pub const EXPAND: &str = "icons/sidebar-expand.svg";
    pub const WARNING: &str = "icons/warning.svg";
    pub const DOC: &str = "icons/doc.svg";
    pub const CHEV_UP: &str = "icons/chev-up.svg";
    pub const CHEV_DOWN: &str = "icons/chev-down.svg";
    pub const EYEDROPPER: &str = "icons/eyedropper.svg";
    pub const FX_OFF: &str = "icons/fx-off.svg";
    pub const FX_CUSTOM: &str = "icons/fx-custom.svg";
    pub const FX_STATIC: &str = "icons/fx-static.svg";
    pub const FX_BREATH: &str = "icons/fx-breath.svg";
    pub const FX_WAVE: &str = "icons/fx-wave.svg";
    pub const FX_CYCLE: &str = "icons/fx-cycle.svg";
    pub const FX_REACTIVE: &str = "icons/fx-reactive.svg";
    pub const SEARCH: &str = "icons/search.svg";
    pub const TRASH: &str = "icons/trash.svg";
    pub const MOUSE: &str = "icons/mouse.svg";
    pub const MEDIA: &str = "icons/media.svg";
    pub const ARROW_BACK: &str = "icons/arrow-back.svg";
    // Advanced Key icons
    pub const AK_RS: &str = "icons/ak-rs.svg";
    pub const AK_SOCD: &str = "icons/ak-socd.svg";
    pub const AK_DKS: &str = "icons/ak-dks.svg";
    pub const AK_MT: &str = "icons/ak-mt.svg";
    pub const AK_TGL: &str = "icons/ak-tgl.svg";
    // Remap Preset icons
    pub const PRESET_DEFAULT: &str = "icons/preset-default.svg";
    pub const PRESET_FUNCTION: &str = "icons/preset-function.svg";
    pub const PRESET_DVORAK: &str = "icons/preset-dvorak.svg";
    pub const PRESET_COLEMAK: &str = "icons/preset-colemak.svg";
    pub const PRESET_WORKMAN: &str = "icons/preset-workman.svg";
    pub const PRESET_1337: &str = "icons/preset-1337.svg";
    pub const PRESET_ABC: &str = "icons/preset-abc.svg";
    // Key & Category icons
    pub const KEY_ARROW_UP: &str = "icons/key-arrow-up.svg";
    pub const KEY_ARROW_DOWN: &str = "icons/key-arrow-down.svg";
    pub const KEY_ARROW_LEFT: &str = "icons/key-arrow-left.svg";
    pub const KEY_ARROW_RIGHT: &str = "icons/key-arrow-right.svg";
    pub const KEY_MEDIA_PLAY: &str = "icons/key-media-play.svg";
    pub const KEY_MEDIA_NEXT: &str = "icons/key-media-next.svg";
    pub const KEY_MEDIA_PREV: &str = "icons/key-media-prev.svg";
    pub const KEY_MEDIA_STOP: &str = "icons/key-media-stop.svg";
    pub const KEY_VOL_MUTE: &str = "icons/key-vol-mute.svg";
    pub const KEY_VOL_UP: &str = "icons/key-vol-up.svg";
    pub const KEY_VOL_DOWN: &str = "icons/key-vol-down.svg";
    pub const KEY_BRIGHT_UP: &str = "icons/key-bright-up.svg";
    pub const KEY_BRIGHT_DOWN: &str = "icons/key-bright-down.svg";
    pub const KEY_MOUSE_L: &str = "icons/key-mouse-l.svg";
    pub const KEY_MOUSE_R: &str = "icons/key-mouse-r.svg";
    pub const KEY_MOUSE_M: &str = "icons/key-mouse-m.svg";
    pub const KEY_MOUSE_4: &str = "icons/key-mouse-4.svg";
    pub const KEY_MOUSE_5: &str = "icons/key-mouse-5.svg";
    pub const CAT_BASIC: &str = "icons/cat-basic.svg";
    pub const CAT_EXTENDED: &str = "icons/cat-extended.svg";
}
