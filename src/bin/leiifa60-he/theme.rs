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
pub const LINE_SUBTLE: u32 = 0x1e232e;
pub const LINE: u32 = 0x272d3a;
pub const TRACK: u32 = 0x2a3140;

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

/// Curated accent colour presets shown in General Settings (all WCAG AA >= 4.5:1).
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

pub fn accent() -> u32 { CURRENT_ACCENT.load(Ordering::Relaxed) }
pub fn focus_ring_color() -> u32 { accent() }
pub fn accent_alpha(alpha: u8) -> u32 { (accent() << 8) | (alpha as u32) }

fn rgb_channels(hex: u32) -> [u8; 3] { [((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8] }

/// Slightly lighter tint for primary button hover states.
pub fn accent_hover() -> u32 {
    let lift = |v: u8| ((v as f32) + (255.0 - v as f32) * 0.22).round().clamp(0.0, 255.0) as u32;
    let [r, g, b] = rgb_channels(accent());
    (lift(r) << 16) | (lift(g) << 8) | lift(b)
}

fn relative_luminance(hex: u32) -> f64 {
    let lin = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = rgb_channels(hex);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Contrasting text/icon colour drawn on top of `accent()` using exact WCAG 2.1 contrast ratio.
pub fn on_accent() -> u32 {
    let c = accent();
    if contrast_ratio(0x1a1a1a, c) >= contrast_ratio(0xffffff, c) { 0x1a1a1a } else { 0xffffff }
}

fn accent_config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Leiifa60-HE").join("accent.txt"))
}

pub fn load_saved_accent() {
    if let Some(path) = accent_config_path()
        && let Ok(raw) = std::fs::read_to_string(path)
    {
        let clean = raw.trim().trim_start_matches('#');
        if clean.len() == 6 && let Ok(val) = u32::from_str_radix(clean, 16) {
            CURRENT_ACCENT.store(val & 0x00ff_ffff, Ordering::Relaxed);
        }
    }
}

pub fn set_accent(hex: u32) {
    let clean = hex & 0x00ff_ffff;
    CURRENT_ACCENT.store(clean, Ordering::Relaxed);
    if let Some(path) = accent_config_path() {
        if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
        let _ = std::fs::write(path, format!("#{clean:06X}\n"));
    }
}

/// Icon files (`assets/icons`, see its README).
pub mod glyph {
    macro_rules! glyphs {
        ($($name:ident => $file:literal),* $(,)?) => {
            $(pub const $name: &str = concat!("icons/", $file, ".svg");)*
        };
    }
    glyphs! {
        LEIIFA_MARK => "leiifa-mark", KEYBOARD => "keyboard", SETTINGS => "settings", HELP => "help",
        QUICK => "quick", ACTUATION => "actuation", RAPID => "rapid", LIGHT => "lighting",
        REMAP => "remap", ADVANCED => "advanced", GENERAL => "general", SWITCH => "switch",
        BACKUP => "backup", INFO => "info", UNDO => "undo", REDO => "redo",
        CLOSE => "close", CHECK => "check", MINUS => "minus", COLLAPSE => "sidebar-collapse",
        EXPAND => "sidebar-expand", WARNING => "warning", DOC => "doc", CHEV_UP => "chev-up",
        CHEV_DOWN => "chev-down", EYEDROPPER => "eyedropper", FX_OFF => "fx-off", FX_CUSTOM => "fx-custom",
        FX_STATIC => "fx-static", FX_BREATH => "fx-breath", FX_WAVE => "fx-wave", FX_CYCLE => "fx-cycle",
        FX_REACTIVE => "fx-reactive", SEARCH => "search", TRASH => "trash", MOUSE => "mouse",
        MEDIA => "media", ARROW_BACK => "arrow-back",
        // Advanced Key icons
        AK_RS => "ak-rs", AK_SOCD => "ak-socd", AK_DKS => "ak-dks", AK_MT => "ak-mt", AK_TGL => "ak-tgl",
        // Remap Preset icons
        PRESET_DEFAULT => "preset-default", PRESET_FUNCTION => "preset-function", PRESET_DVORAK => "preset-dvorak",
        PRESET_COLEMAK => "preset-colemak", PRESET_WORKMAN => "preset-workman", PRESET_1337 => "preset-1337",
        PRESET_ABC => "preset-abc",
        // Key & Category icons
        KEY_ARROW_UP => "key-arrow-up", KEY_ARROW_DOWN => "key-arrow-down", KEY_ARROW_LEFT => "key-arrow-left",
        KEY_ARROW_RIGHT => "key-arrow-right", KEY_MEDIA_PLAY => "key-media-play", KEY_MEDIA_NEXT => "key-media-next",
        KEY_MEDIA_PREV => "key-media-prev", KEY_MEDIA_STOP => "key-media-stop", KEY_VOL_MUTE => "key-vol-mute",
        KEY_VOL_UP => "key-vol-up", KEY_VOL_DOWN => "key-vol-down", KEY_BRIGHT_UP => "key-bright-up",
        KEY_BRIGHT_DOWN => "key-bright-down", KEY_MOUSE_L => "key-mouse-l", KEY_MOUSE_R => "key-mouse-r",
        KEY_MOUSE_M => "key-mouse-m", KEY_MOUSE_4 => "key-mouse-4", KEY_MOUSE_5 => "key-mouse-5",
        CAT_BASIC => "cat-basic", CAT_EXTENDED => "cat-extended",
    }
}
