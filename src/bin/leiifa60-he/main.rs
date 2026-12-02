//! Leiifa60 HE — better driver for the Madlion Mad60 HE v2 (GPUI window).
//!
//!   cargo run --bin leiifa60-he --features leiifa
//!   options: --page quick|actuation|rapid|lighting|remap|advanced|general|switch|backups|help
//!            --select "ZXCVB"   --look black|white
//!            --preview-calibration   (the running-calibration screen; sends nothing)
//!
//! Edits stay as drafts until "Apply changes". Apply re-reads the keyboard,
//! writes only what changed, reads back and shows what the keyboard stored
//! (madctl::draft). All USB work runs on the shared keyboard thread
//! (madctl::worker). The window never builds a packet itself.
#![windows_subsystem = "windows"] // no console window on double-click

mod advanced;
mod assets;
mod fx;
mod help;
mod keyboard;
mod libhmk_ui;
mod pages;
mod remap;
mod theme;
mod widgets;

use futures::StreamExt;
use gpui::{
    App, Application, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, MouseMoveEvent, Pixels, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowOptions, prelude::*, px, size,
};
use madctl::draft::{self, ApplyReport, Drafts, Perf, RemapPreset, Status};
use madctl::features::advanced::{DksEvent, PairMode};
use madctl::features::keymap::{self, LAYOUT, Layer, MACRO_DELAY_DEFAULT_MS, MACRO_DELAY_MAX_MS, MACRO_DELAY_MIN_MS, MacroAction};
use madctl::features::lighting::{self, Effect, Rgb};
use madctl::features::performance::{self as perf, TravelLimits};
use madctl::iap::{self, FirmwareSlot, ParsedIap, UsbMode};
use madctl::libhmk::{
    Actuation, AdvancedKey, GamepadOptions, LibhmkBackup, LibhmkDevice, LibhmkOptions, LibhmkStatus, MacroNode,
    NUM_KEYS, RGB_LED_COUNT, RgbColor, RgbGlobalState, RgbLayer,
};
use madctl::proto::{self, COLS, LiveKey, Rt};
use madctl::switch_check::{CalProgress, SwingMeter};
use madctl::worker::{ConnInfo, Task, Worker};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use widgets::SwitchArt;

pub const APP_NAME: &str = "Leiifa60 HE";
pub const APP_DESCRIPTION: &str = "Better driver for Madlion Mad60 HE v2";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Quick,
    Actuation,
    Rapid,
    Lighting,
    Remap,
    Advanced,
    General,
    Switch,
    Backups,
    Help,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Quick => "Quick Settings",
            Page::Actuation => "Actuation Point",
            Page::Rapid => "Rapid Trigger",
            Page::Lighting => "Lighting",
            Page::Remap => "Remap",
            Page::Advanced => "Advanced Keys",
            Page::General => "General Settings",
            Page::Switch => "Switch Selector",
            Page::Backups => "Backups",
            Page::Help => "About",
        }
    }

    /// 0 = Keyboard, 1 = Settings, 2 = Help.
    pub fn rail(self) -> usize {
        match self {
            Page::Quick | Page::Actuation | Page::Rapid | Page::Lighting | Page::Remap | Page::Advanced => 0,
            Page::General | Page::Switch | Page::Backups => 1,
            Page::Help => 2,
        }
    }

    /// Pages that show the keyboard and let you select keys.
    pub fn has_keyboard(self) -> bool {
        matches!(self, Page::Quick | Page::Actuation | Page::Rapid | Page::Lighting | Page::Remap | Page::Advanced | Page::Switch)
    }

    fn from_arg(s: &str) -> Option<Page> {
        Some(match s {
            "quick" => Page::Quick,
            "actuation" => Page::Actuation,
            "rapid" => Page::Rapid,
            "lighting" => Page::Lighting,
            "remap" => Page::Remap,
            "advanced" => Page::Advanced,
            "general" => Page::General,
            "switch" => Page::Switch,
            "backups" => Page::Backups,
            "help" | "about" => Page::Help,
            _ => return None,
        })
    }
}

/// A value you can drag or type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Field {
    Actuation,
    RtPress,
    RtRelease,
    DzTop,
    DzBottom,
    LightBrightness,
    LightSpeed,
}

impl Field {
    pub fn is_percent(self) -> bool {
        matches!(self, Field::LightBrightness | Field::LightSpeed)
    }
}

/// Which colour picker on the Lighting page is being interacted with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorTarget {
    Main,
    Paint,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorPart {
    Sv,
    Hue,
}

/// Interactive slider / number-box fields for Custom `libhmk` (`373B:1123`) ONLY.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LibhmkField {
    Actuation,
    RtDown,
    RtUp,
    RgbBrightness,
    LayerOpacity,
    LayerSpeed,
    LayerWidth,
    TapTerm,
    DksBottomOut,
}

impl LibhmkField {
    pub fn unit(self) -> &'static str {
        match self {
            LibhmkField::Actuation | LibhmkField::RtDown | LibhmkField::RtUp | LibhmkField::DksBottomOut => "mm",
            LibhmkField::RgbBrightness | LibhmkField::LayerOpacity | LibhmkField::LayerSpeed | LibhmkField::LayerWidth => "%",
            LibhmkField::TapTerm => "ms",
        }
    }

    pub fn is_int(self) -> bool {
        matches!(
            self,
            LibhmkField::RgbBrightness
                | LibhmkField::LayerOpacity
                | LibhmkField::LayerSpeed
                | LibhmkField::LayerWidth
                | LibhmkField::TapTerm
        )
    }
}

/// Which colour slot the left `Colours` picker edits in Custom `libhmk` Layered Lighting Studio.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LibhmkColorSlot {
    BaseA,
    BaseB,
    PaintBrush,
    LayerA,
    LayerB,
}

/// Pending Custom `libhmk` background operation so `on_wake` only toasts & finalizes on `Ok`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LibhmkOp {
    Refresh,
    Save { reboot_note: bool },
    SwitchProfile,
    ResetProfile(u8),
    DuplicateProfile { src: u8, dst: u8 },
    CalStart,
    CalFinish,
    Reboot,
}

/// User-customizable label and icon for onboard Custom profiles (`P1–P4`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileMeta {
    pub name: String,
    pub icon_idx: usize,
}

pub const PROFILE_ICONS: &[(&str, &str)] = &[
    ("Keyboard", theme::glyph::KEYBOARD),
    ("Bolt", theme::glyph::QUICK),
    ("Rapid", theme::glyph::RAPID),
    ("Sparkle", theme::glyph::ADVANCED),
    ("Gaming", theme::glyph::MOUSE),
    ("Glow", theme::glyph::LIGHT),
];

pub fn default_profiles_meta() -> [ProfileMeta; 4] {
    [
        ProfileMeta { name: "Profile 1".into(), icon_idx: 0 },
        ProfileMeta { name: "Profile 2".into(), icon_idx: 1 },
        ProfileMeta { name: "Profile 3".into(), icon_idx: 2 },
        ProfileMeta { name: "Profile 4".into(), icon_idx: 3 },
    ]
}

/// Parsed content of a `.json` file inside `backups/`.
#[derive(Clone)]
pub enum BackupKind {
    Custom(Box<LibhmkBackup>),
    Stock(Box<madctl::backup::Backup>),
    Invalid(String),
}

/// One saved backup file shown on `Page::Backups`.
#[derive(Clone)]
pub struct BackupEntry {
    pub path: PathBuf,
    pub filename: String,
    pub size_bytes: u64,
    pub modified_epoch: u64,
    pub modified_label: String,
    pub kind: BackupKind,
}

/// Result returned by a Custom `libhmk` full-backup restore job.
struct CustomRestoreDone {
    status: LibhmkStatus,
    switch_types: Option<Vec<u8>>,
    reboot_note: bool,
}

/// Drag-and-drop payload from Custom Remap / Gamepad tiles onto virtual keycaps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LibhmkDragPayload {
    Keycode(u8),
    Gamepad(u8),
}

type ColorBoundsMap = Rc<RefCell<HashMap<(ColorTarget, ColorPart), Bounds<Pixels>>>>;

struct LaunchOpts {
    page: Page,
    preselect: String,
    white: bool,
    preview_cal: bool,
    init_layer: Option<Layer>,
    init_macros: bool,
    init_adv: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LightMenu {
    AllEffects,
    FamilyLook,
}

pub struct ColorDrag {
    pub target: ColorTarget,
    pub part: ColorPart,
}

/// Convert RGB (0-255) to HSV: hue 0..360, saturation 0..1, value 0..1.
pub fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let r = c.r as f32 / 255.0;
    let g = c.g as f32 / 255.0;
    let b = c.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() < 1e-6 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let s = if max < 1e-6 { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

/// Convert HSV (hue 0..360, saturation 0..1, value 0..1) to RGB (0-255).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgb::new(
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// What the selected keys hold for one field.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Val {
    /// Nothing selected, or not read yet.
    None,
    Same(f32),
    Mixed(f32, f32),
}

impl Val {
    pub fn get(self) -> Option<f32> {
        match self {
            Val::Same(v) => Some(v),
            _ => None,
        }
    }
    /// Where a slider thumb goes (the lowest value when mixed).
    pub fn thumb(self) -> Option<f32> {
        match self {
            Val::Same(v) | Val::Mixed(v, _) => Some(v),
            Val::None => None,
        }
    }
}

pub struct Toast {
    id: u64,
    pub error: bool,
    pub title: String,
    pub lines: Vec<String>,
}

pub enum Dialog {
    /// The change list, before Apply writes it.
    Review,
    /// Custom libhmk change summary, before Save writes it.
    CustomReview,
    /// "Start calibration?" before it starts (it's a write, and has no cancel).
    Calibrate,
    /// Explicit safety confirmation before flashing firmware over DuckBread IAP (`373B:210D`).
    FlashFirmware,
}

/// Quick-select key groups shown in the keyboard heading row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyGroup {
    Wasd,
    Alphas,
    Modifiers,
}

/// Active keyboard-navigation focus stop (cycled via Tab / Shift+Tab).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FocusArea {
    Rail(usize),
    Sidebar(usize),
    Keyboard,
    PrimaryAction,
}

struct Loaded {
    perf: Perf,
    /// Which keys the keyboard says are calibrated (0x96 0x1F, a plain read).
    cal: Option<Vec<u8>>,
    /// Feature block `rgbArea` flag: true means the keyboard reports lighting locked.
    light_locked: bool,
    /// Active base layer reported by `02 96 13` (WinBase or MacBase).
    active_base: Option<Layer>,
}

/// A calibration run started from Switch Selector.
pub struct Calib {
    pub progress: CalProgress,
    pub started: Instant,
    /// The keys were picked by hand (not the whole keyboard).
    pub partial: bool,
    /// `--preview-calibration`: the screen only, nothing is sent to the keyboard.
    pub preview: bool,
}

pub struct SliderDrag {
    pub field: Field,
    pub vertical: bool,
}

pub struct Leiifa {
    worker: Worker,
    pub conn: ConnInfo,
    seen_session: u64,
    read_task: Option<Task<Loaded>>,
    apply_task: Option<Task<ApplyReport>>,
    cal_start_task: Option<Task<()>>,
    cal_finish_task: Option<Task<Vec<u8>>>,
    pub drafts: Drafts,
    /// True if the keyboard reports `rgbArea = 1` (lighting locked).
    pub light_locked: bool,
    /// HSV cursor for the Main colour picker (keeps hue stable when v or s hits 0).
    pub main_hsv: (f32, f32, f32),
    /// Current colour in the Per-key paint picker.
    pub paint_color: Rgb,
    /// HSV cursor for the Per-key paint picker.
    pub paint_hsv: (f32, f32, f32),
    pub color_drag: Option<ColorDrag>,
    /// Bounds of each colour pad / hue bar from last frame.
    pub color_bounds: ColorBoundsMap,
    /// Hex box currently being typed into (`#rrggbb`).
    pub hex_editing: Option<(ColorTarget, String)>,
    /// RGB channel box being typed into: `(target, channel 0=R 1=G 2=B, text)`.
    pub rgb_editing: Option<(ColorTarget, u8, String)>,
    /// False = RGB boxes (default, like the reference), true = HEX input box.
    pub color_hex_mode: bool,
    /// Open dropdown on the Lighting page, if any.
    pub light_menu: Option<LightMenu>,
    /// Last-frame bounds of each Lighting dropdown trigger.
    pub menu_bounds: Rc<RefCell<HashMap<LightMenu, Bounds<Pixels>>>>,
    /// Calibrated flags per matrix position, as last read.
    pub cal_status: Option<Vec<u8>>,
    /// Running calibration, if any.
    pub calib: Option<Calib>,
    /// Keys the next calibration is for (set when its dialog opens).
    pub cal_targets: BTreeSet<usize>,
    /// Live swing per key, for the "check this key" hint on Switch Selector.
    pub swing: SwingMeter,
    /// Switch Selector: pick by type number instead of by switch model.
    pub switch_by_type: bool,
    pub live: Option<Vec<LiveKey>>,
    pub live_reads: u64,
    pub page: Page,
    /// Selected keys, as matrix positions (row * 14 + col).
    pub selected: BTreeSet<usize>,
    /// While the left button is held on the keyboard: true = drag adds keys, false = removes.
    drag: Option<bool>,
    pub slider: Option<SliderDrag>,
    /// Where each slider was laid out last frame (for mouse → value).
    pub slider_bounds: Rc<RefCell<HashMap<Field, Bounds<Pixels>>>>,
    /// Number box being typed into, and its text.
    pub editing: Option<(Field, String)>,
    /// Rapid trigger: show separate press and release sliders.
    pub split_ui: bool,
    /// Keyboard look: true = white (default), false = black.
    pub white: bool,
    /// Custom `#RRGGBB` accent colour input currently being typed in General Settings.
    pub accent_hex_editing: Option<String>,
    pub sidebar_open: bool,
    /// Narrow window: the full sidebar is open on top of the page.
    pub sidebar_overlay: bool,
    pub toasts: Vec<Toast>,
    next_toast: u64,
    pub dialog: Option<Dialog>,
    pub art: SwitchArt,
    pub focus: FocusHandle,
    // ---- "?" popovers
    /// The "?" under the mouse, and the one clicked open (stays until a click outside or Esc).
    pub help_hover: Option<HelpKey>,
    pub help_pinned: Option<HelpKey>,
    /// Where each "?" was laid out last frame, so its popover can sit next to it.
    pub help_bounds: Rc<RefCell<HashMap<HelpKey, Bounds<Pixels>>>>,
    /// The popover's measured height (to flip it above near the bottom edge).
    pub help_h: Rc<std::cell::Cell<f32>>,
    pub help_anim: usize,
    // ---- motion: each counter restarts one animation
    pub page_anim: usize,
    pub sb_anim: usize,
    /// Sidebar width the last compact/full switch started from.
    pub sb_from: f32,
    pub nav_anim: usize,
    /// Row the sidebar highlight slides from.
    pub nav_from: Option<usize>,
    pub ov_anim: usize,
    pub dlg_anim: usize,
    // ---- Milestone 5 (Remap & Macros) and Milestone 6 (Advanced Keys)
    pub active_layer: Layer,
    pub active_hw_base: Option<Layer>,
    layer_pinned_by_arg: bool,
    pub remap_tab: remap::RemapTab,
    pub remap_search: String,
    pub remap_search_active: bool,
    pub picker_open: [bool; 6],
    pub active_macro: usize,
    pub macro_add_mode: remap::MacroAddMode,
    pub macro_delay_edit: Option<(usize, String)>,
    pub adv_editor: Option<advanced::AdvEditor>,
    pub adv_key_search: String,
    pub adv_key_search_active: bool,
    // ---- Stage 5: Safe 3-Way Firmware Switcher + Custom libhmk (8 kHz + Layered RGB + Wootility Studio)
    pub libhmk: Option<LibhmkStatus>,
    /// Last state read from the Custom libhmk keyboard (`libhmk` is the editable draft).
    pub libhmk_stored: Option<LibhmkStatus>,
    pub libhmk_undo: Vec<LibhmkStatus>,
    pub libhmk_redo: Vec<LibhmkStatus>,
    libhmk_drag_base: Option<LibhmkStatus>,
    libhmk_op: Option<LibhmkOp>,
    pub libhmk_rgb_layer: usize,
    pub libhmk_rgb_editing_base: bool,
    pub libhmk_preset_menu_open: bool,
    pub libhmk_preset_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub libhmk_paint_color: RgbColor,
    pub libhmk_layer: u8,
    pub libhmk_extra_layers: [bool; 4],
    pub libhmk_remap_subtab: u8, // 0=Keys, 1=Gamepad, 2=Macros
    pub libhmk_adv_kind: u8,     // 0=RappySnappy, 1=SOCD, 2=DKS, 3=TapHold, 4=Toggle
    pub libhmk_adv_editing: bool,
    pub libhmk_socd_mode: u8,
    pub libhmk_socd_swap: bool,
    pub libhmk_tap_kc: u8,
    pub libhmk_hold_kc: u8,
    pub libhmk_dks_kc_light: u8,
    pub libhmk_dks_kc_deep: u8,
    pub libhmk_tgl_kc: u8,
    pub libhmk_tap_term: u16,
    pub libhmk_hold_other: bool,
    pub libhmk_dks_bottom_mm: f32,
    pub libhmk_rt_split: bool,
    pub libhmk_macro_mode: u8,   // 2=Tap, 1=Down, 3=Up
    pub libhmk_macro_delay: u16, // ms
    pub libhmk_macro_draft: Vec<(u8, u8, u16)>,
    pub libhmk_slider: Option<(LibhmkField, bool)>,
    pub libhmk_slider_bounds: Rc<RefCell<HashMap<LibhmkField, Bounds<Pixels>>>>,
    pub libhmk_num_editing: Option<(LibhmkField, String)>,
    pub libhmk_color_slot: LibhmkColorSlot,
    pub libhmk_hsv: (f32, f32, f32),
    pub libhmk_color_drag: Option<ColorPart>,
    pub libhmk_color_bounds: Rc<RefCell<HashMap<ColorPart, Bounds<Pixels>>>>,
    pub libhmk_hex_editing: Option<String>,
    pub libhmk_rgb_editing: Option<(u8, String)>,
    pub libhmk_fetch_failed: bool,
    pub libhmk_confirm_action: Option<String>,
    /// Guided calibration on Custom libhmk: `Some((targets, pressed))` while active.
    pub libhmk_cal: Option<(BTreeSet<usize>, BTreeSet<usize>)>,
    /// Per-key physical switch type ID (indexed by 0..61 `libhmk` key index):
    /// 4 = Factory 3.5 mm, 3 = Raptor HE V2 3.4 mm, 5 = 4.0 mm.
    pub libhmk_switch_types: [u8; NUM_KEYS],
    /// Matrix key indices whose switch travel was changed and haven't been calibrated yet.
    pub libhmk_recal_needed: BTreeSet<usize>,
    libhmk_task: Option<Task<LibhmkStatus>>,
    fw_task: Option<Task<String>>,
    pub fw_progress: Arc<Mutex<Option<String>>>,
    pub fw_confirm: Option<(FirmwareSlot, ParsedIap, String)>,
    /// Cached firmware file locations (avoids filesystem I/O on every render frame).
    pub fw_slot_paths: [Option<std::path::PathBuf>; 2],
    /// Last custom firmware build version flashed via Leiifa60 HE (e.g. "2.05").
    pub custom_fw_version: Option<String>,
    /// OS-level keyboard input lock active while calibrating (blocks Win/Alt+Tab/etc.; released on Drop).
    cal_key_lock: Option<CalKeyLock>,
    /// Whether this window is currently active/focused (used to pause idle live USB polling).
    win_active: bool,
    // ---- Milestone 7: Full Backups (Custom + Stock)
    pub backups: Vec<BackupEntry>,
    pub backup_selected: Option<PathBuf>,
    pub backup_confirm: Option<String>,
    backup_save_task: Option<Task<PathBuf>>,
    backup_restore_custom_task: Option<Task<CustomRestoreDone>>,
    backup_restore_stock_task: Option<Task<Vec<String>>>,
    // ---- Phase 7 Nice-to-Haves: Profile Names/Icons, Remap Search/DnD, Click-to-Edit, Gamepad Curve
    pub profile_meta: [ProfileMeta; 4],
    pub profile_editing: Option<(usize, String)>,
    pub profile_icon_picker_open: bool,
    pub libhmk_remap_search: String,
    pub libhmk_remap_search_active: bool,
    pub libhmk_picker_open: [bool; 5],
    pub libhmk_drag_payload: Option<LibhmkDragPayload>,
    pub libhmk_drag_origin: Option<gpui::Point<Pixels>>,
    pub libhmk_drag_pos: Option<gpui::Point<Pixels>>,
    pub libhmk_drag_active: bool,
    pub libhmk_drag_hover_key: Option<usize>,
    pub libhmk_adv_edit_slot: Option<usize>,
    pub libhmk_curve_point: usize,
    // ---- Keyboard navigation, compact tooltips & profile actions menu
    pub focus_area: Option<FocusArea>,
    pub kb_focus_key: Option<usize>,
    pub compact_tooltip: Option<&'static str>,
    pub compact_nav_bounds: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    pub profile_menu_open: bool,
    pub profile_menu_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
}

/// A "?" icon: its topic, and a slot number when one page shows the same topic twice.
pub type HelpKey = (help::Topic, u8);

pub fn idx_of_label(label: &str) -> Option<usize> {
    LAYOUT.iter().find(|k| k.label == label).map(|k| proto::key_index(k.row as usize, k.col as usize))
}

pub fn all_keys() -> BTreeSet<usize> {
    LAYOUT.iter().map(|k| proto::key_index(k.row as usize, k.col as usize)).collect()
}

fn switch_types_config_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("Leiifa60-HE").join("switch_types.txt"))
}

fn custom_fw_version_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("Leiifa60-HE").join("custom_fw_version.txt"))
}

fn load_custom_fw_version() -> Option<String> {
    let raw = std::fs::read_to_string(custom_fw_version_path()?).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn save_custom_fw_version(ver: &str) {
    if let Some(path) = custom_fw_version_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, ver);
    }
}

fn profiles_config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Leiifa60-HE").join("profiles.json"))
}

fn load_profiles_meta() -> [ProfileMeta; 4] {
    let mut out = default_profiles_meta();
    if let Some(path) = profiles_config_path()
        && let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(parsed) = serde_json::from_str::<Vec<ProfileMeta>>(&raw)
    {
        for (i, item) in parsed.into_iter().take(4).enumerate() {
            let trimmed = item.name.trim();
            if !trimmed.is_empty() {
                out[i].name = trimmed.chars().take(24).collect();
            }
            out[i].icon_idx = item.icon_idx % PROFILE_ICONS.len();
        }
    }
    out
}

fn save_profiles_meta(meta: &[ProfileMeta; 4]) {
    if let Some(path) = profiles_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(meta) {
            let _ = std::fs::write(path, json);
        }
    }
}

/// Directory storing saved `.json` backups (next to the `.exe`, or workspace `backups/` during `cargo run`).
pub fn backups_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let in_target = dir.components().any(|c| c.as_os_str() == "target");
        if !in_target {
            return dir.join("backups");
        }
    }
    PathBuf::from("backups")
}

/// Convert seconds since Unix epoch (1970-01-01 00:00:00 UTC) into `(year, month, day, hour, min, sec)`.
fn civil_from_unix_secs(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = (rem / 3600) as u32;
    let min = ((rem % 3600) / 60) as u32;
    let sec = (rem % 60) as u32;
    // Howard Hinnant's civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d, hour, min, sec)
}

#[cfg(windows)]
fn local_timestamp_strings() -> (String, String) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(lp: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    let file_stamp = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        st.year, st.month, st.day, st.hour, st.minute, st.second
    );
    let iso_stamp = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.year, st.month, st.day, st.hour, st.minute, st.second
    );
    (file_stamp, iso_stamp)
}

#[cfg(not(windows))]
fn local_timestamp_strings() -> (String, String) {
    let secs = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, mo, d, h, mi, s) = civil_from_unix_secs(secs);
    (
        format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}"),
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"),
    )
}

fn format_epoch_label(secs: u64) -> String {
    if secs == 0 {
        return "Unknown date".into();
    }
    let (y, mo, d, h, mi, _s) = civil_from_unix_secs(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02} UTC")
}

/// Plain-English single-line summary for a Stock HE 1.01 backup.
pub fn stock_backup_summary(b: &madctl::backup::Backup) -> String {
    let rt_keys = b.rt.iter().filter(|r| r.on).count();
    let macros = b.macros.as_ref().map_or(0, |v| v.iter().filter(|m| !m.is_empty()).count());
    let adv = b.dks.as_ref().map_or(0, Vec::len)
        + b.tap_dance.as_ref().map_or(0, Vec::len)
        + b.key_pairs.as_ref().map_or(0, Vec::len);
    let light_name = b
        .lighting
        .as_ref()
        .map(|l| l.light_info.effect.plain_name())
        .unwrap_or_else(|| "Unknown".into());
    format!(
        "HE {} · {rt_keys} RT {} · {adv} Advanced · {macros} {} · Lighting: {light_name}",
        b.he_version,
        if rt_keys == 1 { "key" } else { "keys" },
        if macros == 1 { "Macro" } else { "Macros" }
    )
}

/// Scan `backups/` for `.json` files, parsed and sorted newest first.
pub fn scan_backups() -> Vec<BackupEntry> {
    let dir = backups_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("json")) {
            continue;
        }
        let filename = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let meta = entry.metadata().ok();
        let size_bytes = meta.as_ref().map_or(0, |m| m.len());
        let modified_epoch = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let modified_label = format_epoch_label(modified_epoch);
        let kind = match std::fs::read_to_string(&path) {
            Ok(raw) => {
                if let Ok(custom) = serde_json::from_str::<LibhmkBackup>(&raw) {
                    match custom.validate() {
                        Ok(()) => BackupKind::Custom(Box::new(custom)),
                        Err(e) => BackupKind::Invalid(format!("Invalid Custom backup: {e:#}")),
                    }
                } else if let Ok(stock) = serde_json::from_str::<madctl::backup::Backup>(&raw) {
                    BackupKind::Stock(Box::new(stock))
                } else {
                    BackupKind::Invalid("Unrecognized JSON backup format.".into())
                }
            }
            Err(e) => BackupKind::Invalid(format!("Could not read file: {e}")),
        };
        entries.push(BackupEntry { path, filename, size_bytes, modified_epoch, modified_label, kind });
    }
    entries.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch).then_with(|| b.filename.cmp(&a.filename)));
    entries
}

/// Temporarily swallows OS keyboard input while calibrating so pressing Win,
/// Alt+Tab, Alt+F4, Tab, Esc, etc. never opens the Start menu or leaves the app.
/// Live Hall-effect depth still reads directly over Raw USB HID, and the mouse
/// stays 100% active. Automatically unhooks on `Drop` or app exit.
#[cfg(windows)]
mod cal_lock {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};

    const WH_KEYBOARD_LL: i32 = 13;
    const WM_QUIT: u32 = 0x0012;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_KEYUP: usize = 0x0101;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_SYSKEYUP: usize = 0x0105;
    const VK_LWIN: usize = 0x5B;
    const VK_RWIN: usize = 0x5C;
    const VK_APPS: usize = 0x5D;

    #[repr(C)]
    struct KbdLlHookStruct {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        lprivate: u32,
    }

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(id_hook: i32, lpfn: Option<HookProc>, hmod: *mut c_void, thread_id: u32) -> *mut c_void;
        fn UnhookWindowsHookEx(hhk: *mut c_void) -> i32;
        fn CallNextHookEx(hhk: *mut c_void, ncode: i32, wparam: usize, lparam: isize) -> isize;
        fn PeekMessageW(lpmsg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
        fn GetMessageW(lpmsg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn PostThreadMessageW(id_thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
    }

    static BLOCKED_VK: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];

    unsafe extern "system" fn ll_kb_proc(code: i32, wparam: usize, lparam: isize) -> isize {
        if code >= 0 && lparam != 0 {
            let vk = unsafe { (*(lparam as *const KbdLlHookStruct)).vk_code as usize };
            match wparam {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if vk < 256 {
                        BLOCKED_VK[vk].store(true, Ordering::Relaxed);
                    }
                    return 1;
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    let was_blocked = vk < 256 && BLOCKED_VK[vk].swap(false, Ordering::Relaxed);
                    if was_blocked || matches!(vk, VK_LWIN | VK_RWIN | VK_APPS) {
                        return 1;
                    }
                }
                _ => {}
            }
        }
        unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
    }

    pub struct CalKeyLock {
        tid: u32,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl CalKeyLock {
        pub fn acquire() -> Option<Self> {
            let (tx, rx) = std::sync::mpsc::sync_channel::<Option<u32>>(1);
            let handle = std::thread::Builder::new()
                .name("cal-key-lock".into())
                .spawn(move || {
                    for slot in &BLOCKED_VK {
                        slot.store(false, Ordering::Relaxed);
                    }
                    unsafe {
                        // Force message queue creation before exposing our thread ID.
                        let mut msg: Msg = std::mem::zeroed();
                        PeekMessageW(&mut msg, null_mut(), 0, 0, 0);
                        let hmod = GetModuleHandleW(null());
                        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_kb_proc), hmod, 0);
                        if hook.is_null() {
                            let _ = tx.send(None);
                            return;
                        }
                        let _ = tx.send(Some(GetCurrentThreadId()));
                        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
                        UnhookWindowsHookEx(hook);
                    }
                    for slot in &BLOCKED_VK {
                        slot.store(false, Ordering::Relaxed);
                    }
                })
                .ok()?;
            match rx.recv().ok().flatten() {
                Some(tid) => Some(Self { tid, handle: Some(handle) }),
                None => {
                    let _ = handle.join();
                    None
                }
            }
        }
    }

    impl Drop for CalKeyLock {
        fn drop(&mut self) {
            unsafe {
                PostThreadMessageW(self.tid, WM_QUIT, 0, 0);
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }
}

#[cfg(not(windows))]
mod cal_lock {
    pub struct CalKeyLock;
    impl CalKeyLock {
        pub fn acquire() -> Option<Self> {
            None
        }
    }
}

use cal_lock::CalKeyLock;

fn load_libhmk_switch_types() -> [u8; NUM_KEYS] {
    let mut out = [perf::MODEL_SWITCH_TYPE; NUM_KEYS];
    if let Some(path) = switch_types_config_path()
        && let Ok(raw) = std::fs::read_to_string(path)
    {
        for (slot, tok) in out.iter_mut().zip(raw.split_whitespace()) {
            if let Ok(id) = tok.parse::<u8>()
                && madctl::switches::get(id).is_some()
            {
                *slot = id;
            }
        }
    }
    out
}

fn save_libhmk_switch_types(types: &[u8; NUM_KEYS]) {
    if let Some(path) = switch_types_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = types.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" ");
        let _ = std::fs::write(path, format!("{body}\n"));
    }
}

impl Leiifa {
    fn new(cx: &mut Context<Self>, opts: LaunchOpts) -> Self {
        let LaunchOpts { page, preselect, white, preview_cal, init_layer, init_macros, init_adv } = opts;
        // The keyboard thread wakes this window through a channel; nothing polls.
        let (wtx, mut wrx) = futures::channel::mpsc::unbounded::<()>();
        let worker = Worker::new(move || {
            let _ = wtx.unbounded_send(());
        });
        cx.spawn(async move |this, cx| {
            while wrx.next().await.is_some() {
                while wrx.try_recv().is_ok() {}
                if this.update(cx, |s, cx| s.on_wake(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let init_subtab = if init_macros { 2 } else { 0 };
        worker.set_live(Self::wants_live(page, preview_cal, UsbMode::Disconnected, init_subtab));
        if preview_cal {
            worker.set_live_gap(Some(Duration::from_millis(perf::CALIBRATION_POLL_MS)));
        }
        let selected: BTreeSet<usize> = LAYOUT
            .iter()
            .filter(|k| k.label.chars().count() == 1 && preselect.contains(k.label))
            .map(|k| proto::key_index(k.row as usize, k.col as usize))
            .collect();
        let initial_backups = if page == Page::Backups { scan_backups() } else { Vec::new() };
        let initial_backup_sel = initial_backups.first().map(|b| b.path.clone());
        let mut this = Self {
            worker,
            conn: ConnInfo {
                connected: false,
                product: String::new(),
                he_version: String::new(),
                caps: madctl::features::firmware::UNKNOWN,
                error: None,
                override_unverified: false,
                session: 0,
                usb_mode: UsbMode::Disconnected,
            },
            seen_session: 0,
            read_task: None,
            apply_task: None,
            cal_start_task: None,
            cal_finish_task: None,
            drafts: Drafts::new(),
            light_locked: false,
            main_hsv: (300.0, 0.9, 0.15),
            paint_color: lighting::PRESET_COLORS[8],
            paint_hsv: rgb_to_hsv(lighting::PRESET_COLORS[8]),
            color_drag: None,
            color_bounds: Rc::new(RefCell::new(HashMap::new())),
            hex_editing: None,
            rgb_editing: None,
            color_hex_mode: false,
            light_menu: None,
            menu_bounds: Rc::new(RefCell::new(HashMap::new())),
            cal_status: None,
            calib: None,
            cal_targets: BTreeSet::new(),
            swing: SwingMeter::new(),
            switch_by_type: false,
            live: None,
            live_reads: 0,
            page,
            selected,
            drag: None,
            slider: None,
            slider_bounds: Rc::new(RefCell::new(HashMap::new())),
            editing: None,
            split_ui: false,
            white,
            accent_hex_editing: None,
            sidebar_open: true,
            sidebar_overlay: false,
            toasts: Vec::new(),
            next_toast: 0,
            dialog: None,
            art: SwitchArt::load(),
            focus: cx.focus_handle(),
            help_hover: None,
            help_pinned: None,
            help_bounds: Rc::new(RefCell::new(HashMap::new())),
            help_h: Rc::new(std::cell::Cell::new(0.0)),
            help_anim: 0,
            page_anim: 0,
            sb_anim: 0,
            sb_from: 0.0,
            nav_anim: 0,
            nav_from: None,
            ov_anim: 0,
            dlg_anim: 0,
            active_layer: init_layer.unwrap_or(Layer::WinBase),
            active_hw_base: None,
            layer_pinned_by_arg: init_layer.is_some(),
            remap_tab: if init_macros { remap::RemapTab::Macros } else { remap::RemapTab::Keys },
            remap_search: String::new(),
            remap_search_active: false,
            picker_open: [true; 6],
            active_macro: 0,
            macro_add_mode: remap::MacroAddMode::Tap,
            macro_delay_edit: None,
            adv_editor: None,
            adv_key_search: String::new(),
            adv_key_search_active: false,
            libhmk: None,
            libhmk_stored: None,
            libhmk_undo: Vec::new(),
            libhmk_redo: Vec::new(),
            libhmk_drag_base: None,
            libhmk_op: None,
            libhmk_rgb_layer: 0,
            libhmk_rgb_editing_base: true,
            libhmk_preset_menu_open: false,
            libhmk_preset_bounds: Rc::new(RefCell::new(None)),
            libhmk_paint_color: RgbColor::from_u32(0xFF_C4_00),
            libhmk_layer: 0,
            libhmk_extra_layers: [true, false, false, false],
            libhmk_remap_subtab: if init_macros { 2 } else { 0 },
            libhmk_adv_kind: init_adv.unwrap_or(0),
            libhmk_adv_editing: init_adv.is_some(),
            libhmk_socd_mode: 0,
            libhmk_socd_swap: false,
            libhmk_tap_kc: 0x27,       // Esc
            libhmk_hold_kc: 0x7B,      // L-Ctrl
            libhmk_dks_kc_light: 0x18, // W
            libhmk_dks_kc_deep: 0x7C,  // L-Shift
            libhmk_tgl_kc: 0x7C,       // L-Shift
            libhmk_tap_term: 180,
            libhmk_hold_other: true,
            libhmk_dks_bottom_mm: 3.20,
            libhmk_rt_split: false,
            libhmk_macro_mode: 2,
            libhmk_macro_delay: 20,
            libhmk_macro_draft: Vec::new(),
            libhmk_slider: None,
            libhmk_slider_bounds: Rc::new(RefCell::new(HashMap::new())),
            libhmk_num_editing: None,
            libhmk_color_slot: LibhmkColorSlot::BaseA,
            libhmk_hsv: rgb_to_hsv(Rgb::new(0xFF, 0xC4, 0x00)),
            libhmk_color_drag: None,
            libhmk_color_bounds: Rc::new(RefCell::new(HashMap::new())),
            libhmk_hex_editing: None,
            libhmk_rgb_editing: None,
            libhmk_fetch_failed: false,
            libhmk_confirm_action: None,
            libhmk_cal: None,
            libhmk_switch_types: load_libhmk_switch_types(),
            libhmk_recal_needed: BTreeSet::new(),
            libhmk_task: None,
            fw_task: None,
            fw_progress: Arc::new(Mutex::new(None)),
            fw_confirm: None,
            fw_slot_paths: [FirmwareSlot::StockHe101.locate(), FirmwareSlot::CustomLibhmk.locate()],
            custom_fw_version: load_custom_fw_version(),
            cal_key_lock: None,
            win_active: true,
            backups: initial_backups,
            backup_selected: initial_backup_sel,
            backup_confirm: None,
            backup_save_task: None,
            backup_restore_custom_task: None,
            backup_restore_stock_task: None,
            profile_meta: load_profiles_meta(),
            profile_editing: None,
            profile_icon_picker_open: false,
            libhmk_remap_search: String::new(),
            libhmk_remap_search_active: false,
            libhmk_picker_open: [true; 5],
            libhmk_drag_payload: None,
            libhmk_drag_origin: None,
            libhmk_drag_pos: None,
            libhmk_drag_active: false,
            libhmk_drag_hover_key: None,
            libhmk_adv_edit_slot: None,
            libhmk_curve_point: 1,
            focus_area: None,
            kb_focus_key: None,
            compact_tooltip: None,
            compact_nav_bounds: Rc::new(RefCell::new(HashMap::new())),
            profile_menu_open: false,
            profile_menu_bounds: Rc::new(RefCell::new(None)),
        }
        .with_preview_calibration(preview_cal, cx);
        if let Some(kind) = init_adv {
            this.open_new_adv_editor(kind);
        }
        this
    }

    /// `--preview-calibration`: show the running-calibration screen for the
    /// selected keys without sending anything (for screenshots and review).
    fn with_preview_calibration(mut self, on: bool, cx: &mut Context<Self>) -> Self {
        if on {
            let targets = if self.selected.is_empty() { all_keys() } else { self.selected.clone() };
            let partial = targets != all_keys();
            self.calib = Some(Calib { progress: CalProgress::new(targets), started: Instant::now(), partial, preview: true });
            self.tick_while_calibrating(cx);
        }
        self
    }

    /// Something happened on the keyboard thread.
    fn on_wake(&mut self, cx: &mut Context<Self>) {
        let was_connected = self.conn.connected;
        let prev_mode = self.conn.usb_mode;
        self.conn = self.worker.info();
        if self.conn.usb_mode != prev_mode {
            // Re-evaluate live polling cadence for the new mode (e.g. don't poll live on Switch page in Custom mode).
            self.sync_live();
        }
        if self.conn.usb_mode == UsbMode::CustomLibhmk {
            if prev_mode != UsbMode::CustomLibhmk {
                self.libhmk_fetch_failed = false;
                // Clear stale Stock editor state so it can never hijack Custom clicks.
                self.adv_editor = None;
            }
            if (prev_mode != UsbMode::CustomLibhmk || (self.libhmk.is_none() && !self.libhmk_fetch_failed))
                && self.libhmk_task.is_none()
                && self.fw_task.is_none()
            {
                self.refresh_libhmk();
            }
        } else if prev_mode == UsbMode::CustomLibhmk || self.libhmk.is_some() {
            self.libhmk = None;
            self.libhmk_stored = None;
            self.libhmk_undo.clear();
            self.libhmk_redo.clear();
            self.libhmk_drag_base = None;
            self.libhmk_op = None;
            self.live = None;
            self.libhmk_slider = None;
            self.libhmk_color_drag = None;
            self.libhmk_num_editing = None;
            self.libhmk_hex_editing = None;
            self.libhmk_rgb_editing = None;
            self.libhmk_preset_menu_open = false;
            self.profile_menu_open = false;
            self.libhmk_adv_editing = false;
            self.libhmk_macro_draft.clear();
            self.libhmk_socd_swap = false;
            self.libhmk_confirm_action = None;
            self.libhmk_cal = None;
            self.libhmk_fetch_failed = false;
            self.sync_live();
            if prev_mode == UsbMode::CustomLibhmk && self.fw_task.is_none() && self.conn.usb_mode == UsbMode::Disconnected {
                self.toast(true, "Keyboard disconnected", vec!["Custom libhmk keyboard was unplugged.".into()], cx);
            }
        }
        if self.conn.connected && self.conn.session != self.seen_session {
            self.seen_session = self.conn.session;
            self.read_all();
            if self.conn.session > 1 {
                self.toast(false, "Keyboard connected again", vec!["Read its settings again; your unsaved edits are kept.".into()], cx);
            }
        }
        if was_connected && !self.conn.connected {
            if self.fw_task.is_none() {
                let mut lines = vec![self.conn.error.clone().unwrap_or_default()];
                if self.drafts.is_dirty() {
                    lines.push("Your unsaved edits are kept. Plug it back in to apply them.".into());
                }
                self.toast(true, "Keyboard disconnected", lines, cx);
            }
            self.live = None;
            if self.calib.take().is_some() {
                self.worker.set_live_gap(None);
                self.sync_live();
                self.toast(
                    true,
                    "Calibration stopped",
                    vec!["The keyboard was unplugged while calibrating. Plug it in and calibrate again.".into()],
                    cx,
                );
            }
        }
        if let Some(t) = &mut self.read_task
            && let Some(r) = t.take()
        {
            self.read_task = None;
            match r {
                Ok(l) => {
                    let first_load = self.drafts.stored().is_none();
                    self.drafts.set_stored(l.perf);
                    self.cal_status = l.cal;
                    self.light_locked = l.light_locked;
                    self.active_hw_base = l.active_base;
                    if first_load && !self.layer_pinned_by_arg
                        && let Some(base) = l.active_base
                    {
                        self.active_layer = base;
                    }
                    self.sync_main_hsv(first_load);
                }
                Err(e) => self.toast(true, "Couldn't read the keyboard", vec![e], cx),
            }
        }
        if let Some(t) = &mut self.apply_task
            && let Some(r) = t.take()
        {
            self.apply_task = None;
            match r {
                Ok(report) => self.apply_done(report, cx),
                Err(e) => self.toast(true, "Nothing was written", vec![e], cx),
            }
        }
        if let Some(t) = &mut self.cal_start_task
            && let Some(r) = t.take()
        {
            self.cal_start_task = None;
            match r {
                Ok(()) => {
                    let targets = std::mem::take(&mut self.cal_targets);
                    let partial = targets != all_keys();
                    self.calib = Some(Calib { progress: CalProgress::new(targets), started: Instant::now(), partial, preview: false });
                    self.live = None;
                    // read no faster than the web app while calibrating
                    self.worker.set_live_gap(Some(Duration::from_millis(perf::CALIBRATION_POLL_MS)));
                    self.sync_live();
                    self.tick_while_calibrating(cx);
                }
                Err(e) => self.toast(true, "Calibration didn't start", vec![e], cx),
            }
        }
        if let Some(t) = &mut self.cal_finish_task
            && let Some(r) = t.take()
        {
            self.cal_finish_task = None;
            match r {
                Ok(status) => self.calibration_done(status, cx),
                Err(e) => self.toast(
                    true,
                    "Finish and save failed",
                    vec![e, "Calibration may still be running. Try Finish and save again.".into()],
                    cx,
                ),
            }
        }
        if let Some(t) = &mut self.libhmk_task
            && let Some(r) = t.take()
        {
            self.libhmk_task = None;
            let op = self.libhmk_op.take().unwrap_or(LibhmkOp::Refresh);
            match r {
                Ok(st) => {
                    self.libhmk_fetch_failed = false;
                    if self.conn.usb_mode == UsbMode::CustomLibhmk {
                        let profile_changed = self.libhmk_stored.as_ref().is_some_and(|s| s.profile != st.profile);
                        match op {
                            LibhmkOp::Save { reboot_note } => {
                                self.libhmk_stored = Some(st.clone());
                                self.libhmk = Some(st);
                                self.libhmk_sync_hsv_from_status();
                                if reboot_note {
                                    self.toast(
                                        false,
                                        "Saved — reboot required",
                                        vec!["Click Reboot Keyboard in General Settings (or replug USB) for polling-rate / XInput changes.".into()],
                                        cx,
                                    );
                                } else {
                                    self.toast(false, "Saved to keyboard", vec![], cx);
                                }
                            }
                            LibhmkOp::SwitchProfile => {
                                self.reset_libhmk_profile_ui();
                                self.libhmk_stored = Some(st.clone());
                                self.libhmk = Some(st);
                                self.libhmk_sync_hsv_from_status();
                            }
                            LibhmkOp::ResetProfile(p) => {
                                self.reset_libhmk_profile_ui();
                                self.libhmk_stored = Some(st.clone());
                                self.libhmk = Some(st);
                                self.libhmk_sync_hsv_from_status();
                                self.toast(false, format!("Profile {} reset to defaults", p + 1), vec![], cx);
                            }
                            LibhmkOp::DuplicateProfile { src, dst } => {
                                if self.libhmk_is_dirty() && !profile_changed {
                                    let cal = st.key_cal;
                                    self.libhmk_stored = Some(st);
                                    if let Some(d) = self.libhmk.as_mut() {
                                        d.key_cal = cal;
                                    }
                                } else {
                                    self.libhmk_stored = Some(st.clone());
                                    self.libhmk = Some(st);
                                    self.libhmk_sync_hsv_from_status();
                                }
                                self.toast(false, format!("Copied Profile {} → Profile {}", src + 1, dst + 1), vec![], cx);
                            }
                            LibhmkOp::CalFinish => {
                                if let Some((targets, _)) = self.libhmk_cal.take() {
                                    for m_idx in targets {
                                        self.libhmk_recal_needed.remove(&m_idx);
                                    }
                                }
                                self.sync_live();
                                if self.libhmk_is_dirty() && !profile_changed {
                                    let cal = st.key_cal;
                                    self.libhmk_stored = Some(st);
                                    if let Some(d) = self.libhmk.as_mut() {
                                        d.key_cal = cal;
                                    }
                                } else {
                                    self.libhmk_stored = Some(st.clone());
                                    self.libhmk = Some(st);
                                    self.libhmk_sync_hsv_from_status();
                                }
                                self.toast(false, "Calibration saved", vec![], cx);
                            }
                            LibhmkOp::CalStart => {
                                if self.libhmk_is_dirty() && !profile_changed {
                                    let cal = st.key_cal;
                                    self.libhmk_stored = Some(st);
                                    if let Some(d) = self.libhmk.as_mut() {
                                        d.key_cal = cal;
                                    }
                                } else {
                                    self.libhmk_stored = Some(st.clone());
                                    self.libhmk = Some(st);
                                    self.libhmk_sync_hsv_from_status();
                                }
                            }
                            LibhmkOp::Refresh | LibhmkOp::Reboot => {
                                if self.libhmk_stored.is_none() || profile_changed {
                                    self.reset_libhmk_profile_ui();
                                    self.libhmk_stored = Some(st.clone());
                                    self.libhmk = Some(st);
                                    self.libhmk_sync_hsv_from_status();
                                } else if self.libhmk_is_dirty() {
                                    // Preserve unsaved draft edits while updating stored baseline + calibration telemetry.
                                    let cal = st.key_cal;
                                    self.libhmk_stored = Some(st);
                                    if let Some(d) = self.libhmk.as_mut() {
                                        d.key_cal = cal;
                                    }
                                } else {
                                    self.libhmk_stored = Some(st.clone());
                                    self.libhmk = Some(st);
                                    self.libhmk_sync_hsv_from_status();
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    self.libhmk_fetch_failed = self.libhmk.is_none();
                    if matches!(op, LibhmkOp::CalStart) {
                        self.libhmk_cal = None;
                        self.sync_live();
                    }
                    let title = match op {
                        LibhmkOp::Save { .. } => "Save failed",
                        LibhmkOp::SwitchProfile => "Profile switch failed",
                        LibhmkOp::ResetProfile(_) => "Profile reset failed",
                        LibhmkOp::DuplicateProfile { .. } => "Profile copy failed",
                        LibhmkOp::CalStart => "Calibration failed to start",
                        LibhmkOp::CalFinish => "Failed to save calibration",
                        LibhmkOp::Reboot => "Reboot failed",
                        LibhmkOp::Refresh => "Could not read keyboard settings",
                    };
                    self.toast(true, title, vec![e], cx);
                }
            }
        }
        if let Some(t) = &mut self.fw_task
            && let Some(r) = t.take()
        {
            self.fw_task = None;
            *self.fw_progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
            self.drafts = Drafts::new();
            self.libhmk = None;
            self.libhmk_stored = None;
            self.libhmk_undo.clear();
            self.libhmk_redo.clear();
            self.libhmk_drag_base = None;
            self.libhmk_op = None;
            self.libhmk_fetch_failed = false;
            self.libhmk_cal = None;
            self.libhmk_recal_needed.clear();
            self.adv_editor = None;
            self.sync_live();
            match r {
                Ok(summary) => {
                    self.custom_fw_version = load_custom_fw_version();
                    self.toast(false, "Firmware update complete", vec![summary], cx);
                    self.reconnect(cx);
                }
                Err(e) => self.toast(true, "Firmware update failed", vec![e], cx),
            }
        }
        if let Some(t) = &mut self.backup_save_task
            && let Some(r) = t.take()
        {
            self.backup_save_task = None;
            match r {
                Ok(path) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.refresh_backups();
                    self.backup_selected = Some(path);
                    self.toast(false, "Backup saved", vec![format!("Saved to backups/{name}")], cx);
                }
                Err(e) => self.toast(true, "Backup failed", vec![e], cx),
            }
        }
        if let Some(t) = &mut self.backup_restore_custom_task
            && let Some(r) = t.take()
        {
            self.backup_restore_custom_task = None;
            match r {
                Ok(CustomRestoreDone { status: st, switch_types: sw_opt, reboot_note }) => {
                    if let Some(sw) = sw_opt
                        && sw.len() == NUM_KEYS
                    {
                        for (i, &id) in sw.iter().enumerate() {
                            if madctl::switches::get(id).is_some() {
                                self.libhmk_switch_types[i] = id;
                            }
                        }
                        save_libhmk_switch_types(&self.libhmk_switch_types);
                    }
                    self.reset_libhmk_profile_ui();
                    self.libhmk_stored = Some(st.clone());
                    self.libhmk = Some(st);
                    self.libhmk_sync_hsv_from_status();
                    let mut lines = vec!["All 4 profiles, lighting, macros, and settings have been restored.".into()];
                    if reboot_note {
                        lines.push("Click Reboot Keyboard in General Settings (or replug USB) for polling-rate / Gamepad changes.".into());
                    }
                    self.toast(false, "Backup restored to keyboard", lines, cx);
                }
                Err(e) => self.toast(true, "Restore failed", vec![e], cx),
            }
        }
        if let Some(t) = &mut self.backup_restore_stock_task
            && let Some(r) = t.take()
        {
            self.backup_restore_stock_task = None;
            match r {
                Ok(log) => {
                    self.read_all();
                    self.toast(false, "Backup restored to keyboard", log, cx);
                }
                Err(e) => self.toast(true, "Restore failed", vec![e], cx),
            }
        }
        if let Some(l) = self.worker.take_live() {
            if self.conn.usb_mode != UsbMode::CustomLibhmk && self.page == Page::Switch && self.calib.is_none() {
                self.swing.update(&l);
            }
            // a reading taken before "start" finished must not count, so only
            // readings that arrive while a run exists are used
            if let Some(c) = &mut self.calib {
                c.progress.update(&l);
            }
            if let Some((targets, pressed)) = &mut self.libhmk_cal {
                for (i, k) in l.iter().enumerate() {
                    // status holds raw 0..255 stroke; >= 178 (~70%) works identically for 3.4, 3.5, and 4.0 mm switches.
                    if targets.contains(&i) && k.status >= 178 {
                        pressed.insert(i);
                    }
                }
            }
            self.live = Some(l);
            self.live_reads += 1;
        }
        cx.notify();
    }

    /// Live depth is read on Quick Settings, Actuation Point (Visual Feedback), Custom Remap -> Gamepad
    /// (live joystick & curve tester), during calibration, and on Switch Selector (Stock HE 1.01).
    fn wants_live(page: Page, calibrating: bool, usb_mode: UsbMode, libhmk_remap_subtab: u8) -> bool {
        if usb_mode == UsbMode::CustomLibhmk {
            calibrating
                || matches!(page, Page::Quick | Page::Actuation)
                || (page == Page::Remap && libhmk_remap_subtab == 1)
        } else {
            calibrating || matches!(page, Page::Quick | Page::Actuation | Page::Switch)
        }
    }

    pub fn sync_live(&mut self) {
        let cal = self.calib.is_some() || self.libhmk_cal.is_some();
        let lock_keys = self.libhmk_cal.is_some() || self.calib.as_ref().is_some_and(|c| !c.preview);
        if lock_keys && self.cal_key_lock.is_none() {
            self.cal_key_lock = CalKeyLock::acquire();
        } else if !lock_keys {
            self.cal_key_lock = None;
        }
        let want = (self.win_active || cal) && Self::wants_live(self.page, cal, self.conn.usb_mode, self.libhmk_remap_subtab);
        self.worker.set_live(want);
        if !want {
            self.live = None;
        }
    }

    /// Redraw once a second while calibrating, so the timer moves.
    fn tick_while_calibrating(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let running = this
                    .update(cx, |s, cx| {
                        cx.notify();
                        s.calib.is_some()
                    })
                    .unwrap_or(false);
                if !running {
                    break;
                }
            }
        })
        .detach();
    }

    fn read_all(&mut self) {
        self.read_task = Some(self.worker.spawn(|kb, _| {
            let perf = draft::read_perf(kb)?;
            let cal = proto::calibration_status(kb).ok();
            let light_locked = perf.features.rgb_area != 0;
            let active_base = keymap::get_active_layer(kb).ok().and_then(|a| a.base);
            Ok(Loaded { perf, cal, light_locked, active_base })
        }));
    }

    pub fn busy(&self) -> bool {
        self.read_task.is_some()
            || self.apply_task.is_some()
            || self.cal_start_task.is_some()
            || self.cal_finish_task.is_some()
            || self.libhmk_task.is_some()
            || self.fw_task.is_some()
            || self.backup_save_task.is_some()
            || self.backup_restore_custom_task.is_some()
            || self.backup_restore_stock_task.is_some()
    }

    // ------------------------------------------------------------ Milestone 7: Backups (Custom + Stock)

    pub fn refresh_backups(&mut self) {
        self.backups = scan_backups();
        if let Some(sel) = &self.backup_selected {
            if !self.backups.iter().any(|b| &b.path == sel) {
                self.backup_selected = self.backups.first().map(|b| b.path.clone());
            }
        } else {
            self.backup_selected = self.backups.first().map(|b| b.path.clone());
        }
    }

    pub fn save_backup_now(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.backup_confirm = None;
        let dir = backups_dir();
        let (file_stamp, created_at) = local_timestamp_strings();
        if self.conn.usb_mode == UsbMode::CustomLibhmk {
            let sw = self.libhmk_switch_types;
            self.backup_save_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
                let backup = dev.read_full_backup(Some(sw), created_at)?;
                std::fs::create_dir_all(&dir)?;
                let path = dir.join(format!("custom-libhmk-{file_stamp}.json"));
                let json = serde_json::to_string_pretty(&backup)?;
                std::fs::write(&path, json)?;
                Ok(path)
            }));
            cx.notify();
        } else if self.conn.connected {
            self.backup_save_task = Some(self.worker.spawn(move |kb, _| {
                let backup = madctl::backup::read_all(kb)?;
                std::fs::create_dir_all(&dir)?;
                let path = dir.join(format!("stock-he101-{file_stamp}.json"));
                let json = serde_json::to_string_pretty(&backup)?;
                std::fs::write(&path, json)?;
                Ok(path)
            }));
            cx.notify();
        } else {
            self.toast(true, "Keyboard not connected", vec!["Plug in your keyboard to save a backup.".into()], cx);
        }
    }

    pub fn restore_selected_backup(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        let Some(sel_path) = self.backup_selected.clone() else {
            return;
        };
        let Some(entry) = self.backups.iter().find(|b| b.path == sel_path).cloned() else {
            return;
        };
        self.backup_confirm = None;
        match entry.kind {
            BackupKind::Custom(backup) => {
                if self.conn.usb_mode != UsbMode::CustomLibhmk {
                    self.toast(
                        true,
                        "Firmware mode mismatch",
                        vec!["Switch to Custom firmware in General Settings to restore a Custom backup.".into()],
                        cx,
                    );
                    return;
                }
                let prev_opts = self.libhmk_stored.as_ref().map(|s| s.options);
                let reboot_note = prev_opts.is_some_and(|o| {
                    o.high_polling_rate_enabled != backup.options.high_polling_rate_enabled
                        || o.xinput_enabled != backup.options.xinput_enabled
                });
                let sw_opt = backup.switch_types.clone();
                self.backup_restore_custom_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
                    dev.restore_full_backup(&backup)?;
                    let status = dev.read_status()?;
                    Ok(CustomRestoreDone { status, switch_types: sw_opt, reboot_note })
                }));
                cx.notify();
            }
            BackupKind::Stock(backup) => {
                if self.conn.usb_mode != UsbMode::StockHe101 || !self.can_write() {
                    self.toast(
                        true,
                        "Cannot restore Stock backup right now",
                        vec!["Connect your keyboard on Stock HE 1.01 firmware with writes enabled.".into()],
                        cx,
                    );
                    return;
                }
                self.backup_restore_stock_task = Some(self.worker.spawn(move |kb, caps| {
                    madctl::backup::write_all(kb, caps, &backup)
                }));
                cx.notify();
            }
            BackupKind::Invalid(err) => {
                self.toast(true, "Invalid backup file", vec![err], cx);
            }
        }
    }

    pub fn delete_backup_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.backup_confirm = None;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match std::fs::remove_file(path) {
            Ok(()) => {
                self.refresh_backups();
                self.toast(false, "Backup deleted", vec![name], cx);
            }
            Err(e) => {
                self.toast(true, "Could not delete backup", vec![format!("{e}")], cx);
            }
        }
    }

    // ------------------------------------------------------------ Phase 7: Profile Names & Icons (P1-P4)

    pub fn profile_name(&self, idx: usize) -> &str {
        self.profile_meta.get(idx).map(|m| m.name.as_str()).unwrap_or("Profile")
    }

    pub fn profile_icon(&self, idx: usize) -> &'static str {
        let i = self.profile_meta.get(idx).map_or(0, |m| m.icon_idx) % PROFILE_ICONS.len();
        PROFILE_ICONS[i].1
    }

    pub fn start_profile_rename(&mut self, idx: usize) {
        let idx = idx.min(3);
        self.editing = None;
        self.hex_editing = None;
        self.rgb_editing = None;
        self.accent_hex_editing = None;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.remap_search_active = false;
        self.libhmk_remap_search_active = false;
        self.adv_key_search_active = false;
        self.macro_delay_edit = None;
        self.profile_editing = Some((idx, self.profile_meta[idx].name.clone()));
    }

    pub fn commit_profile_rename(&mut self) {
        if let Some((idx, raw)) = self.profile_editing.take()
            && idx < 4
        {
            let trimmed = raw.trim();
            let name = if trimmed.is_empty() {
                format!("Profile {}", idx + 1)
            } else {
                trimmed.chars().take(24).collect()
            };
            if self.profile_meta[idx].name != name {
                self.profile_meta[idx].name = name;
                save_profiles_meta(&self.profile_meta);
            }
        }
    }

    pub fn set_profile_icon(&mut self, idx: usize, icon_idx: usize) {
        if idx < 4 {
            self.profile_meta[idx].icon_idx = icon_idx % PROFILE_ICONS.len();
            save_profiles_meta(&self.profile_meta);
        }
    }

    // ------------------------------------------------------------ Phase 7: Remap Drag-Drop, Right-Click & Click-to-Edit

    pub fn libhmk_start_drag(&mut self, payload: LibhmkDragPayload, pos: gpui::Point<Pixels>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_drag_payload = Some(payload);
        self.libhmk_drag_origin = Some(pos);
        self.libhmk_drag_pos = Some(pos);
        self.libhmk_drag_active = false;
        self.libhmk_drag_hover_key = None;
    }

    pub fn libhmk_update_drag(&mut self, pos: gpui::Point<Pixels>) -> bool {
        if self.libhmk_drag_payload.is_none() {
            return false;
        }
        self.libhmk_drag_pos = Some(pos);
        if !self.libhmk_drag_active
            && let Some(orig) = self.libhmk_drag_origin
        {
            let dx = f32::from(pos.x - orig.x);
            let dy = f32::from(pos.y - orig.y);
            if dx * dx + dy * dy >= 36.0 {
                self.libhmk_drag_active = true;
            }
        }
        self.libhmk_drag_active
    }

    pub fn libhmk_clear_drag(&mut self) -> bool {
        let had = self.libhmk_drag_payload.is_some() || self.libhmk_drag_active || self.libhmk_drag_hover_key.is_some();
        self.libhmk_drag_payload = None;
        self.libhmk_drag_origin = None;
        self.libhmk_drag_pos = None;
        self.libhmk_drag_active = false;
        self.libhmk_drag_hover_key = None;
        had
    }

    pub fn libhmk_drop_on_key(&mut self, m_idx: usize, led_idx: usize, cx: &mut Context<Self>) -> bool {
        if !self.libhmk_drag_active || led_idx >= NUM_KEYS {
            return false;
        }
        let Some(payload) = self.libhmk_drag_payload else {
            return false;
        };
        self.libhmk_clear_drag();
        if self.busy() || self.calibrating() || self.conn.usb_mode != UsbMode::CustomLibhmk {
            return false;
        }
        let Some(prof) = self.libhmk.as_ref().map(|s| s.profile) else {
            return false;
        };
        match payload {
            LibhmkDragPayload::Keycode(code) => {
                let layer = (self.libhmk_layer as usize).min(madctl::libhmk::NUM_LAYERS - 1);
                if let Some(mut next) = self.libhmk.as_ref().map(|s| s.keymaps[layer]) {
                    next[led_idx] = code;
                    self.selected.clear();
                    self.selected.insert(m_idx);
                    self.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                    return true;
                }
            }
            LibhmkDragPayload::Gamepad(btn) => {
                if let Some(mut next) = self.libhmk.as_ref().map(|s| s.gamepad_buttons) {
                    next[led_idx] = btn;
                    self.selected.clear();
                    self.selected.insert(m_idx);
                    self.libhmk_set_gamepad_buttons(prof, next, cx);
                    return true;
                }
            }
        }
        false
    }

    pub fn key_right_click(&mut self, _m_idx: usize, led_idx: usize, cx: &mut Context<Self>) {
        if self.conn.usb_mode != UsbMode::CustomLibhmk || self.busy() || self.calibrating() || led_idx >= NUM_KEYS {
            return;
        }
        if self.page != Page::Remap {
            return;
        }
        let Some(prof) = self.libhmk.as_ref().map(|s| s.profile) else {
            return;
        };
        match self.libhmk_remap_subtab {
            0 => {
                let layer = (self.libhmk_layer as usize).min(madctl::libhmk::NUM_LAYERS - 1);
                if let Some(mut next) = self.libhmk.as_ref().map(|s| s.keymaps[layer]) {
                    let target_code = if layer == 0 {
                        libhmk_ui::default_main_keycode(led_idx)
                    } else {
                        0x01 // Transparent on Fn layers
                    };
                    if next[led_idx] != target_code {
                        next[led_idx] = target_code;
                        self.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                    }
                }
            }
            1 => {
                if let Some(mut next) = self.libhmk.as_ref().map(|s| s.gamepad_buttons)
                    && next[led_idx] != 0
                {
                    next[led_idx] = 0;
                    self.libhmk_set_gamepad_buttons(prof, next, cx);
                }
            }
            2 => {
                let layer = self.libhmk_layer.min(3);
                let slot = self.libhmk.as_ref().and_then(|st| {
                    st.advanced_keys.iter().position(|ak| {
                        ak.layer == layer
                            && ak.key == led_idx as u8
                            && matches!(ak.data, madctl::libhmk::AdvancedKeyData::Macro { .. })
                    })
                });
                if let Some(s) = slot {
                    self.libhmk_delete_macro_slot(s as u8, cx);
                }
            }
            _ => {}
        }
    }

    pub fn libhmk_load_macro_for_edit(&mut self, layer: u8, key: u8, head: u8, cx: &mut Context<Self>) {
        let Some(nodes) = self.libhmk.as_ref().map(|s| s.macros) else {
            return;
        };
        let steps = libhmk_ui::read_macro_chain(&nodes, head);
        self.libhmk_layer = layer.min(3);
        if self.libhmk_layer > 0 {
            self.libhmk_extra_layers[self.libhmk_layer as usize] = true;
        }
        self.selected.clear();
        if let Some(pk) = LAYOUT.get(key as usize) {
            self.selected.insert(proto::key_index(pk.row as usize, pk.col as usize));
        }
        self.libhmk_macro_draft = steps;
        cx.notify();
    }

    pub fn libhmk_load_advanced_for_edit(&mut self, slot_idx: usize, ak: AdvancedKey, cx: &mut Context<Self>) {
        use madctl::libhmk::{AdvancedKeyData, display_mm_for};
        let layer = ak.layer.min(3);
        if let AdvancedKeyData::Macro { head } = ak.data {
            self.libhmk_remap_subtab = 2;
            self.set_page(Page::Remap);
            self.libhmk_load_macro_for_edit(layer, ak.key, head, cx);
            return;
        }
        self.libhmk_layer = layer;
        if layer > 0 {
            self.libhmk_extra_layers[layer as usize] = true;
        }
        self.selected.clear();
        if let Some(pk) = LAYOUT.get(ak.key as usize) {
            self.selected.insert(proto::key_index(pk.row as usize, pk.col as usize));
        }
        self.libhmk_socd_swap = false;
        match ak.data {
            AdvancedKeyData::NullBind { secondary_key, behavior, .. } => {
                if let Some(pk2) = LAYOUT.get(secondary_key as usize) {
                    self.selected.insert(proto::key_index(pk2.row as usize, pk2.col as usize));
                }
                if behavior == 4 {
                    self.libhmk_adv_kind = 0;
                } else {
                    self.libhmk_adv_kind = 1;
                    self.libhmk_socd_mode = behavior.min(4);
                    // Preserve Key 1 / Key 2 order since selected_libhmk_keys() sorts ascending.
                    self.libhmk_socd_swap = ak.key > secondary_key;
                }
            }
            AdvancedKeyData::Dks { keycodes, bottom_out_point, .. } => {
                self.libhmk_adv_kind = 2;
                self.libhmk_dks_kc_light = keycodes[0];
                self.libhmk_dks_kc_deep = keycodes[1];
                let travel = self.libhmk_key_travel(ak.key as usize);
                self.libhmk_dks_bottom_mm = display_mm_for(bottom_out_point, travel);
            }
            AdvancedKeyData::TapHold { tap_keycode, hold_keycode, tapping_term, hold_on_other_key_press } => {
                self.libhmk_adv_kind = 3;
                self.libhmk_tap_kc = tap_keycode;
                self.libhmk_hold_kc = hold_keycode;
                self.libhmk_tap_term = tapping_term.clamp(80, 500);
                self.libhmk_hold_other = hold_on_other_key_press;
            }
            AdvancedKeyData::Toggle { keycode, .. } => {
                self.libhmk_adv_kind = 4;
                self.libhmk_tgl_kc = keycode;
            }
            AdvancedKeyData::Macro { .. } | AdvancedKeyData::None => return,
        }
        self.libhmk_adv_edit_slot = Some(slot_idx);
        self.libhmk_adv_editing = true;
        cx.notify();
    }

    pub fn flashing(&self) -> bool {
        self.fw_task.is_some()
    }

    pub fn fw_progress_text(&self) -> Option<String> {
        self.fw_progress.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn libhmk_saving(&self) -> bool {
        matches!(self.libhmk_op, Some(LibhmkOp::Save { .. }))
    }

    // ------------------------------------------------------------ Stage 5: libhmk Drafts + 3-Way Firmware Switcher

    pub fn libhmk_is_dirty(&self) -> bool {
        match (&self.libhmk_stored, &self.libhmk) {
            (Some(s), Some(d)) => !s.settings_eq(d),
            _ => false,
        }
    }

    pub fn libhmk_change_count(&self) -> usize {
        match (&self.libhmk_stored, &self.libhmk) {
            (Some(s), Some(d)) => s.change_count(d),
            _ => 0,
        }
    }

    fn libhmk_rgb_non_tachyon_dirty(s: &LibhmkStatus, d: &LibhmkStatus) -> bool {
        let global_other = match (s.rgb, d.rgb) {
            (Some(a), Some(b)) => {
                a.brightness != b.brightness
                    || a.brightness_unlock != b.brightness_unlock
                    || a.preset_id != b.preset_id
                    || a.base_mode != b.base_mode
                    || a.base_dir != b.base_dir
                    || a.base_color_a != b.base_color_a
                    || a.base_color_b != b.base_color_b
            }
            (None, None) => false,
            _ => true,
        };
        global_other || s.layers != d.layers || s.per_key != d.per_key
    }

    fn libhmk_macros_dirty(s: &LibhmkStatus, d: &LibhmkStatus) -> bool {
        if s.macros != d.macros {
            return true;
        }
        s.advanced_keys.iter().zip(d.advanced_keys.iter()).any(|(a, b)| {
            a != b
                && (matches!(a.data, madctl::libhmk::AdvancedKeyData::Macro { .. })
                    || matches!(b.data, madctl::libhmk::AdvancedKeyData::Macro { .. }))
        })
    }

    fn libhmk_advanced_non_macro_dirty(s: &LibhmkStatus, d: &LibhmkStatus) -> bool {
        s.advanced_keys.iter().zip(d.advanced_keys.iter()).any(|(a, b)| {
            if a == b {
                return false;
            }
            let a_non_macro = a.kind_id() != 0 && !matches!(a.data, madctl::libhmk::AdvancedKeyData::Macro { .. });
            let b_non_macro = b.kind_id() != 0 && !matches!(b.data, madctl::libhmk::AdvancedKeyData::Macro { .. });
            a_non_macro || b_non_macro
        })
    }

    /// Plain-English summary of unsaved Custom `libhmk` edits (`stored` vs `draft`).
    pub fn libhmk_change_summary(&self) -> Vec<String> {
        let (Some(s), Some(d)) = (&self.libhmk_stored, &self.libhmk) else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        let act_n = (0..NUM_KEYS)
            .filter(|&k| s.actuation[k].actuation_point != d.actuation[k].actuation_point)
            .count();
        if act_n > 0 {
            lines.push(format!(
                "Actuation point changed on {act_n} {}",
                if act_n == 1 { "key" } else { "keys" }
            ));
        }
        let rt_n = (0..NUM_KEYS)
            .filter(|&k| {
                let a = s.actuation[k];
                let b = d.actuation[k];
                a.rt_down != b.rt_down || a.rt_up != b.rt_up || a.continuous != b.continuous
            })
            .count();
        if rt_n > 0 {
            lines.push(format!(
                "Rapid Trigger changed on {rt_n} {}",
                if rt_n == 1 { "key" } else { "keys" }
            ));
        }
        if s.rgb.map(|r| r.tachyon_mode) != d.rgb.map(|r| r.tachyon_mode) {
            let on = d.rgb.is_some_and(|r| r.tachyon_mode);
            lines.push(format!("Tachyon Mode {}", if on { "enabled" } else { "disabled" }));
        }
        if Self::libhmk_rgb_non_tachyon_dirty(s, d) {
            lines.push("RGB lighting settings modified".into());
        }
        let layer_n = (0..madctl::libhmk::NUM_LAYERS)
            .filter(|&l| s.keymaps[l] != d.keymaps[l])
            .count();
        if layer_n > 0 {
            lines.push(format!(
                "Keymap modified on {layer_n} {}",
                if layer_n == 1 { "layer" } else { "layers" }
            ));
        }
        if Self::libhmk_advanced_non_macro_dirty(s, d) {
            lines.push("Advanced keys modified".into());
        }
        if Self::libhmk_macros_dirty(s, d) {
            lines.push("Macros modified".into());
        }
        if s.gamepad_buttons != d.gamepad_buttons || s.gamepad_options != d.gamepad_options {
            lines.push("Gamepad bindings modified".into());
        }
        if s.options.high_polling_rate_enabled != d.options.high_polling_rate_enabled {
            let rate = if d.options.high_polling_rate_enabled { "8000 Hz" } else { "1000 Hz" };
            lines.push(format!("USB polling rate changed to {rate}"));
        }
        if s.options.xinput_enabled != d.options.xinput_enabled {
            let state = if d.options.xinput_enabled { "enabled" } else { "disabled" };
            lines.push(format!("XInput gamepad mode {state}"));
        }
        if s.options.raw_extra != d.options.raw_extra {
            lines.push("Hardware options modified".into());
        }
        lines
    }

    /// True if `page` has unsaved draft changes (used for sidebar dirty dots).
    pub fn page_is_dirty(&self, page: Page) -> bool {
        if self.conn.usb_mode == UsbMode::CustomLibhmk {
            let (Some(s), Some(d)) = (&self.libhmk_stored, &self.libhmk) else {
                return false;
            };
            match page {
                Page::Quick => {
                    s.actuation != d.actuation
                        || s.rgb.map(|r| r.tachyon_mode) != d.rgb.map(|r| r.tachyon_mode)
                }
                Page::Actuation => (0..NUM_KEYS)
                    .any(|k| s.actuation[k].actuation_point != d.actuation[k].actuation_point),
                Page::Rapid => (0..NUM_KEYS).any(|k| {
                    let a = s.actuation[k];
                    let b = d.actuation[k];
                    a.rt_down != b.rt_down || a.rt_up != b.rt_up || a.continuous != b.continuous
                }),
                Page::Lighting => Self::libhmk_rgb_non_tachyon_dirty(s, d),
                Page::Remap => {
                    s.keymaps != d.keymaps
                        || s.gamepad_buttons != d.gamepad_buttons
                        || s.gamepad_options != d.gamepad_options
                        || Self::libhmk_macros_dirty(s, d)
                }
                Page::Advanced => Self::libhmk_advanced_non_macro_dirty(s, d),
                Page::General => s.options != d.options,
                Page::Switch | Page::Backups | Page::Help => false,
            }
        } else {
            let areas = self.drafts.dirty_areas();
            if areas.is_empty() {
                return false;
            }
            use draft::Area;
            match page {
                Page::Quick => areas.iter().any(|a| {
                    matches!(
                        a,
                        Area::Actuation
                            | Area::RapidTrigger
                            | Area::Deadzone
                            | Area::FalseTouch
                            | Area::Competitive
                    )
                }),
                Page::Actuation => areas.iter().any(|a| {
                    matches!(a, Area::Actuation | Area::Deadzone | Area::FalseTouch | Area::Competitive)
                }),
                Page::Rapid => areas.iter().any(|a| matches!(a, Area::RapidTrigger)),
                Page::Lighting => areas.iter().any(|a| matches!(a, Area::Lighting | Area::CustomColors)),
                Page::Remap => areas.iter().any(|a| matches!(a, Area::Keymap | Area::Macros)),
                Page::Advanced => areas
                    .iter()
                    .any(|a| matches!(a, Area::Dks | Area::TapDance | Area::KeyPairs)),
                Page::Switch => areas.iter().any(|a| matches!(a, Area::SwitchType)),
                Page::General => areas.iter().any(|a| matches!(a, Area::Features)),
                Page::Backups | Page::Help => false,
            }
        }
    }

    pub fn libhmk_can_undo(&self) -> bool {
        !self.libhmk_undo.is_empty()
    }

    pub fn libhmk_can_redo(&self) -> bool {
        !self.libhmk_redo.is_empty()
    }

    fn push_libhmk_undo(&mut self, before: LibhmkStatus) {
        if self.libhmk_undo.len() >= 64 {
            self.libhmk_undo.remove(0);
        }
        self.libhmk_undo.push(before);
        self.libhmk_redo.clear();
    }

    pub fn libhmk_edit(&mut self, f: impl FnOnce(&mut LibhmkStatus)) {
        if self.busy() || self.calibrating() {
            return;
        }
        let Some(before) = self.libhmk.clone() else { return };
        if let Some(draft) = self.libhmk.as_mut() {
            f(draft);
            if !draft.settings_eq(&before) {
                self.push_libhmk_undo(before);
            }
        }
    }

    pub fn libhmk_undo(&mut self) {
        if self.busy() || self.calibrating() {
            return;
        }
        if let Some(mut prev) = self.libhmk_undo.pop() {
            if let Some(cur) = self.libhmk.as_ref() {
                // Keep live hardware calibration telemetry & firmware version intact across undo.
                prev.key_cal = cur.key_cal;
                prev.version = cur.version;
            }
            if let Some(cur) = self.libhmk.replace(prev) {
                self.libhmk_redo.push(cur);
            }
            self.libhmk_sync_hsv_from_status();
        }
    }

    pub fn libhmk_redo(&mut self) {
        if self.busy() || self.calibrating() {
            return;
        }
        if let Some(mut next) = self.libhmk_redo.pop() {
            if let Some(cur) = self.libhmk.as_ref() {
                next.key_cal = cur.key_cal;
                next.version = cur.version;
            }
            if let Some(cur) = self.libhmk.replace(next) {
                self.libhmk_undo.push(cur);
            }
            self.libhmk_sync_hsv_from_status();
        }
    }

    pub fn libhmk_revert(&mut self) {
        if self.busy() || self.calibrating() {
            return;
        }
        let Some(mut stored) = self.libhmk_stored.clone() else { return };
        if self.libhmk_is_dirty() {
            if let Some(cur) = self.libhmk.as_ref() {
                stored.key_cal = cur.key_cal;
                stored.version = cur.version;
            }
            if let Some(cur) = self.libhmk.replace(stored) {
                self.push_libhmk_undo(cur);
            }
            self.libhmk_sync_hsv_from_status();
        }
    }

    /// Matrix indices of keys with unsaved edits on the current Custom `libhmk` page.
    pub fn libhmk_dirty_keys(&self) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        let (Some(s), Some(d)) = (&self.libhmk_stored, &self.libhmk) else {
            return out;
        };
        let layer = self.libhmk_layer.min(3);
        let mark_led = |out: &mut BTreeSet<usize>, led_idx: usize| {
            if let Some(pk) = LAYOUT.get(led_idx) {
                out.insert(proto::key_index(pk.row as usize, pk.col as usize));
            }
        };
        match self.page {
            Page::Actuation => {
                for k in 0..NUM_KEYS {
                    if s.actuation[k].actuation_point != d.actuation[k].actuation_point {
                        mark_led(&mut out, k);
                    }
                }
            }
            Page::Rapid => {
                for k in 0..NUM_KEYS {
                    let a = s.actuation[k];
                    let b = d.actuation[k];
                    if a.rt_down != b.rt_down || a.rt_up != b.rt_up || a.continuous != b.continuous {
                        mark_led(&mut out, k);
                    }
                }
            }
            Page::Quick => {
                for k in 0..NUM_KEYS {
                    if s.actuation[k] != d.actuation[k] {
                        mark_led(&mut out, k);
                    }
                }
            }
            Page::Lighting => {
                for k in 0..RGB_LED_COUNT {
                    if s.per_key[k] != d.per_key[k] {
                        mark_led(&mut out, k);
                    }
                }
            }
            Page::Remap => {
                if self.libhmk_remap_subtab == 1 {
                    for k in 0..NUM_KEYS {
                        if s.gamepad_buttons[k] != d.gamepad_buttons[k] {
                            mark_led(&mut out, k);
                        }
                    }
                } else if self.libhmk_remap_subtab == 2 {
                    for idx in 0..madctl::libhmk::NUM_ADVANCED_KEYS {
                        if s.advanced_keys[idx] != d.advanced_keys[idx] {
                            for ak in [s.advanced_keys[idx], d.advanced_keys[idx]] {
                                if ak.layer == layer && matches!(ak.data, madctl::libhmk::AdvancedKeyData::Macro { .. }) {
                                    mark_led(&mut out, ak.key as usize);
                                }
                            }
                        }
                    }
                } else {
                    let l = layer as usize;
                    for k in 0..NUM_KEYS {
                        if s.keymaps[l][k] != d.keymaps[l][k] {
                            mark_led(&mut out, k);
                        }
                    }
                }
            }
            Page::Advanced => {
                for idx in 0..madctl::libhmk::NUM_ADVANCED_KEYS {
                    if s.advanced_keys[idx] != d.advanced_keys[idx] {
                        for ak in [s.advanced_keys[idx], d.advanced_keys[idx]] {
                            if ak.kind_id() != 0 && ak.layer == layer {
                                mark_led(&mut out, ak.key as usize);
                                if let madctl::libhmk::AdvancedKeyData::NullBind { secondary_key, .. } = ak.data {
                                    mark_led(&mut out, secondary_key as usize);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        out
    }

    pub fn libhmk_save(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        if self.busy() || self.calibrating() || !self.libhmk_is_dirty() {
            return;
        }
        let (Some(stored), Some(draft)) = (self.libhmk_stored.clone(), self.libhmk.clone()) else {
            return;
        };
        let needs_reboot = stored.options.xinput_enabled != draft.options.xinput_enabled
            || stored.options.high_polling_rate_enabled != draft.options.high_polling_rate_enabled;
        self.libhmk_op = Some(LibhmkOp::Save { reboot_note: needs_reboot });
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
            let _ = dev.apply_diff(&stored, &draft)?;
            dev.read_status()
        }));
        cx.notify();
    }

    pub fn refresh_libhmk(&mut self) {
        if self.libhmk_task.is_some() || self.fw_task.is_some() {
            return;
        }
        self.libhmk_op = Some(LibhmkOp::Refresh);
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(|dev| dev.read_status()));
    }

    pub fn libhmk_apply_preset(&mut self, preset_id: u8, cx: &mut Context<Self>) {
        let unlock = self.libhmk.as_ref().and_then(|s| s.rgb).is_some_and(|r| r.brightness_unlock);
        let Some((rgb_st, layers)) = madctl::libhmk::rgb_preset_config(preset_id, unlock) else {
            return;
        };
        self.libhmk_edit(|st| {
            st.rgb = Some(rgb_st);
            st.layers = layers;
        });
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_update_rgb(&mut self, next: RgbGlobalState, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.rgb = Some(next);
        });
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_update_layer(&mut self, idx: u8, layer: RgbLayer, cx: &mut Context<Self>) {
        let slot = (idx as usize).min(madctl::libhmk::RGB_MAX_LAYERS - 1);
        self.libhmk_edit(|st| {
            st.layers[slot] = layer;
            if let Some(r) = st.rgb.as_mut() {
                r.preset_id = 0xFF;
            }
        });
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_paint_selected_keys(&mut self, color: RgbColor, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        let sel = self.selected.clone();
        self.libhmk_edit(|st| {
            let mut changed = false;
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if led_idx < RGB_LED_COUNT {
                    let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                    if sel.contains(&m_idx) {
                        st.per_key[led_idx] = color;
                        changed = true;
                    }
                }
            }
            if changed && let Some(r) = st.rgb.as_mut() {
                r.base_mode = 3;
                r.preset_id = 0xFF;
            }
        });
        cx.notify();
    }

    pub fn libhmk_fill_all_per_key(&mut self, color: RgbColor, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.per_key = [color; RGB_LED_COUNT];
            if let Some(r) = st.rgb.as_mut() {
                r.base_mode = 3;
                r.preset_id = 0xFF;
            }
        });
        cx.notify();
    }

    pub fn libhmk_update_options(&mut self, next: LibhmkOptions, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.options = next;
        });
        cx.notify();
    }

    pub fn libhmk_key_switch_type(&self, led_idx: usize) -> u8 {
        self.libhmk_switch_types.get(led_idx).copied().unwrap_or(perf::MODEL_SWITCH_TYPE)
    }

    pub fn libhmk_key_travel(&self, led_idx: usize) -> f32 {
        madctl::switches::get(self.libhmk_key_switch_type(led_idx)).map_or(3.5, |s| s.travel_max)
    }

    pub fn libhmk_live_mm(&self, led_idx: usize, m_idx: usize) -> f32 {
        self.live
            .as_ref()
            .and_then(|l| l.get(m_idx))
            .map(|k| madctl::libhmk::dist_to_mm_for(k.status, self.libhmk_key_travel(led_idx)))
            .unwrap_or(0.0)
    }

    /// Matrix indices of keys needing calibration: changed switch travel, unsaved flash span,
    /// or runtime auto-expanded span (e.g. swapped to a longer/stronger switch).
    pub fn libhmk_flagged_keys(&self) -> BTreeSet<usize> {
        let mut out = self.libhmk_recal_needed.clone();
        if let Some(cal) = self.libhmk.as_ref().and_then(|s| s.key_cal.as_ref()) {
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if led_idx < NUM_KEYS && cal[led_idx].needs_calibration() {
                    out.insert(proto::key_index(pk.row as usize, pk.col as usize));
                }
            }
        }
        out
    }

    pub fn libhmk_set_switch_type(&mut self, switch_type: u8, cx: &mut Context<Self>) {
        if self.libhmk_cal.is_some() {
            return;
        }
        let targets = self.libhmk_target_keys();
        if targets.is_empty() {
            return;
        }
        let mut changed = false;
        for &led_idx in &targets {
            if led_idx < NUM_KEYS && self.libhmk_switch_types[led_idx] != switch_type {
                self.libhmk_switch_types[led_idx] = switch_type;
                let pk = &LAYOUT[led_idx];
                self.libhmk_recal_needed.insert(proto::key_index(pk.row as usize, pk.col as usize));
                changed = true;
            }
        }
        if changed {
            save_libhmk_switch_types(&self.libhmk_switch_types);
        }
        cx.notify();
    }

    pub fn libhmk_start_calibration(&mut self, cx: &mut Context<Self>) {
        let all = all_keys();
        let targets = if self.selected.is_empty() { all } else { self.selected.clone() };
        self.libhmk_start_calibration_for(targets, cx);
    }

    pub fn libhmk_start_calibration_for(&mut self, targets: BTreeSet<usize>, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() || targets.is_empty() {
            return;
        }
        let all = all_keys();
        let full_board = targets.len() == all.len();
        let hmk_keys: Vec<u8> = LAYOUT
            .iter()
            .enumerate()
            .filter_map(|(led_idx, pk)| {
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                (led_idx < NUM_KEYS && targets.contains(&m_idx)).then_some(led_idx as u8)
            })
            .collect();
        self.libhmk_confirm_action = None;
        self.libhmk_cal = Some((targets, BTreeSet::new()));
        self.sync_live();
        if full_board {
            // Full-board calibration resets resting baselines + bottom-out thresholds first.
            self.libhmk_op = Some(LibhmkOp::CalStart);
            self.libhmk_task = Some(self.worker.spawn_libhmk_dev(|dev| {
                dev.recalibrate()?;
                dev.read_status()
            }));
        } else if !hmk_keys.is_empty() {
            // Per-key calibration resets rest + bottom-out ONLY for the target keys (0xE8).
            self.libhmk_op = Some(LibhmkOp::CalStart);
            self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
                let _ = dev.reset_key_calibration(&hmk_keys)?;
                dev.read_status()
            }));
        }
        cx.notify();
    }

    pub fn libhmk_finish_calibration(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.libhmk_cal.is_none() {
            return;
        }
        self.libhmk_confirm_action = None;
        self.libhmk_op = Some(LibhmkOp::CalFinish);
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(|dev| {
            dev.save_calibration_threshold()?;
            dev.read_status()
        }));
        cx.notify();
    }

    pub fn libhmk_cancel_calibration(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.libhmk_cal = None;
        self.libhmk_confirm_action = None;
        self.sync_live();
        self.refresh_libhmk();
        self.toast(
            false,
            "Calibration cancelled",
            vec!["Temporary calibration baselines were reset for those keys. Replug or calibrate again when ready.".into()],
            cx,
        );
        cx.notify();
    }

    pub fn libhmk_reboot(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_op = Some(LibhmkOp::Reboot);
        self.libhmk_task = Some(self.worker.spawn_raw(|_slot, _wake| {
            let dev = LibhmkDevice::open()?;
            dev.reboot()?;
            std::thread::sleep(Duration::from_millis(1800));
            let dev2 = LibhmkDevice::open()?;
            dev2.read_status()
        }));
        self.toast(false, "Rebooting keyboard…", vec!["USB will re-enumerate with your new polling-rate / XInput settings.".into()], cx);
        cx.notify();
    }

    pub fn selected_libhmk_keys(&self) -> Vec<u8> {
        LAYOUT
            .iter()
            .enumerate()
            .filter_map(|(led_idx, pk)| {
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                (led_idx < NUM_KEYS && self.selected.contains(&m_idx)).then_some(led_idx as u8)
            })
            .collect()
    }

    /// Reset per-profile UI state ONLY after a profile switch/reset succeeds (never clears `libhmk_stored` prematurely).
    fn reset_libhmk_profile_ui(&mut self) {
        self.libhmk_layer = 0;
        self.libhmk_extra_layers = [true, false, false, false];
        self.libhmk_macro_draft.clear();
        self.libhmk_rt_split = false;
        self.libhmk_adv_editing = false;
        self.libhmk_adv_edit_slot = None;
        self.libhmk_socd_swap = false;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.libhmk_confirm_action = None;
        self.profile_menu_open = false;
        self.libhmk_undo.clear();
        self.libhmk_redo.clear();
        self.libhmk_drag_base = None;
        self.libhmk_clear_drag();
    }

    pub fn libhmk_switch_profile(&mut self, profile: u8, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_confirm_action = None;
        self.libhmk_op = Some(LibhmkOp::SwitchProfile);
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
            dev.set_profile(profile)?;
            dev.read_status()
        }));
        cx.notify();
    }

    pub fn libhmk_reset_profile(&mut self, profile: u8, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_confirm_action = None;
        self.libhmk_op = Some(LibhmkOp::ResetProfile(profile));
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
            dev.reset_profile(profile)?;
            dev.read_status()
        }));
        cx.notify();
    }

    pub fn libhmk_duplicate_profile(&mut self, dst: u8, src: u8, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_confirm_action = None;
        self.libhmk_op = Some(LibhmkOp::DuplicateProfile { src, dst });
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
            dev.duplicate_profile(dst, src)?;
            dev.read_status()
        }));
        cx.notify();
    }

    pub fn libhmk_set_keymap_layer(&mut self, _profile: u8, layer: u8, keys: [u8; NUM_KEYS], cx: &mut Context<Self>) {
        let l = (layer as usize).min(madctl::libhmk::NUM_LAYERS - 1);
        let prev = self.libhmk_stored.as_ref().map(|s| s.keymaps[l]);
        if let Err(e) = madctl::libhmk::validate_keymap_sp_boot(prev.as_ref(), &keys) {
            self.toast(true, "Blocked keycode", vec![format!("{e:#}")], cx);
            return;
        }
        self.libhmk_edit(|st| {
            st.keymaps[l] = keys;
        });
        cx.notify();
    }

    pub fn libhmk_set_actuation(&mut self, _profile: u8, map: [Actuation; NUM_KEYS], cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.actuation = map;
        });
        cx.notify();
    }

    pub fn libhmk_set_advanced_key(&mut self, _profile: u8, slot: u8, ak: AdvancedKey, cx: &mut Context<Self>) {
        let s = slot as usize;
        if s >= madctl::libhmk::NUM_ADVANCED_KEYS {
            return;
        }
        self.libhmk_edit(|st| {
            if let madctl::libhmk::AdvancedKeyData::Macro { head } = st.advanced_keys[s].data {
                libhmk_ui::free_macro_chain(&mut st.macros, head);
            }
            st.advanced_keys[s] = ak;
        });
        cx.notify();
    }

    /// Save an Advanced Key while clearing ALL conflicting slots on `(layer, k1[, k2])`
    /// (including `NullBind { secondary_key }`) and freeing any overwritten macro chains.
    pub fn libhmk_save_advanced_key_clean(&mut self, ak: AdvancedKey, cx: &mut Context<Self>) -> bool {
        if self.busy() || self.calibrating() {
            return false;
        }
        let Some(cur) = self.libhmk.as_ref() else { return false };
        let k1 = ak.key;
        let k2 = match ak.data {
            madctl::libhmk::AdvancedKeyData::NullBind { secondary_key, .. } => Some(secondary_key),
            _ => None,
        };
        let hits = |a: &AdvancedKey, k: u8| -> bool {
            a.key == k || matches!(a.data, madctl::libhmk::AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k)
        };
        let mut conflicting: Vec<usize> = cur
            .advanced_keys
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                (a.kind_id() != 0 && a.layer == ak.layer && (hits(a, k1) || k2.is_some_and(|b| hits(a, b)))).then_some(i)
            })
            .collect();
        if let Some(edit_s) = self.libhmk_adv_edit_slot
            && edit_s < madctl::libhmk::NUM_ADVANCED_KEYS
            && !conflicting.contains(&edit_s)
        {
            conflicting.insert(0, edit_s);
        }
        let target_slot = conflicting
            .first()
            .copied()
            .or_else(|| cur.advanced_keys.iter().position(|a| a.kind_id() == 0));
        let Some(slot_idx) = target_slot else {
            self.toast(true, "All 32 slots are full", vec!["Delete an unused binding first.".into()], cx);
            return false;
        };
        self.libhmk_adv_edit_slot = None;
        self.libhmk_edit(|st| {
            for &ci in &conflicting {
                if let madctl::libhmk::AdvancedKeyData::Macro { head } = st.advanced_keys[ci].data {
                    libhmk_ui::free_macro_chain(&mut st.macros, head);
                }
                st.advanced_keys[ci] = AdvancedKey::default();
            }
            st.advanced_keys[slot_idx] = ak;
        });
        cx.notify();
        true
    }

    /// Bind the current `libhmk_macro_draft` onto `(layer, key)`, clearing ALL conflicting
    /// slots (including `NullBind { secondary_key }`) and freeing any previous macro chains.
    pub fn libhmk_bind_macro_draft(&mut self, layer: u8, key: u8, cx: &mut Context<Self>) -> bool {
        if self.busy() || self.calibrating() || self.libhmk_macro_draft.is_empty() {
            return false;
        }
        let Some(cur) = self.libhmk.as_ref() else { return false };
        let hits = |a: &AdvancedKey, k: u8| -> bool {
            a.key == k || matches!(a.data, madctl::libhmk::AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k)
        };
        let conflicting: Vec<usize> = cur
            .advanced_keys
            .iter()
            .enumerate()
            .filter_map(|(i, a)| (a.kind_id() != 0 && a.layer == layer && hits(a, key)).then_some(i))
            .collect();
        let target_slot = conflicting
            .first()
            .copied()
            .or_else(|| cur.advanced_keys.iter().position(|a| a.kind_id() == 0));
        let Some(slot_idx) = target_slot else {
            self.toast(true, "All 32 slots are full", vec!["Delete an unused binding first.".into()], cx);
            return false;
        };
        let mut nodes = cur.macros;
        for &ci in &conflicting {
            if let madctl::libhmk::AdvancedKeyData::Macro { head } = cur.advanced_keys[ci].data {
                libhmk_ui::free_macro_chain(&mut nodes, head);
            }
        }
        let free: Vec<usize> = nodes.iter().enumerate().filter_map(|(i, n)| (n.action == 0).then_some(i)).collect();
        if free.len() < self.libhmk_macro_draft.len() {
            self.toast(true, "Not enough macro space", vec![], cx);
            return false;
        }
        let head = free[0] as u8;
        for (idx, &(kc, act, delay)) in self.libhmk_macro_draft.iter().enumerate() {
            let next = if idx + 1 < self.libhmk_macro_draft.len() {
                free[idx + 1] as u8
            } else {
                madctl::libhmk::MACRO_NODE_NONE
            };
            nodes[free[idx]] = MacroNode { keycode: kc, action: act, delay, next };
        }
        let ak = AdvancedKey { layer, key, data: madctl::libhmk::AdvancedKeyData::Macro { head } };
        self.libhmk_macro_draft.clear();
        self.libhmk_edit(|st| {
            for &ci in &conflicting {
                st.advanced_keys[ci] = AdvancedKey::default();
            }
            st.macros = nodes;
            st.advanced_keys[slot_idx] = ak;
        });
        cx.notify();
        true
    }

    pub fn libhmk_delete_macro_slot(&mut self, slot: u8, cx: &mut Context<Self>) {
        let s = slot as usize;
        if s >= madctl::libhmk::NUM_ADVANCED_KEYS {
            return;
        }
        self.libhmk_edit(|st| {
            if let madctl::libhmk::AdvancedKeyData::Macro { head } = st.advanced_keys[s].data {
                libhmk_ui::free_macro_chain(&mut st.macros, head);
            }
            st.advanced_keys[s] = AdvancedKey::default();
        });
        cx.notify();
    }

    pub fn libhmk_set_gamepad_buttons(&mut self, _profile: u8, btns: [u8; NUM_KEYS], cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.gamepad_buttons = btns;
        });
        cx.notify();
    }

    pub fn libhmk_set_gamepad_options(&mut self, _profile: u8, opts: GamepadOptions, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.gamepad_options = opts;
        });
        cx.notify();
    }

    // ---- Custom libhmk interactive sliders, number boxes & 2D SV/Hue colour picker ----

    pub fn libhmk_has_selection(&self) -> bool {
        !self.selected.is_empty()
    }

    pub fn libhmk_target_keys(&self) -> Vec<usize> {
        self.selected_libhmk_keys().into_iter().map(|k| k as usize).collect()
    }

    pub fn libhmk_range(&self, f: LibhmkField) -> (f32, f32, f32) {
        match f {
            // Cap actuation 0.05 mm below shortest selected switch travel (dist <= 254):
            // firmware checks strict `distance > actuation_point` on u8 (0..=255) when RT is on.
            LibhmkField::Actuation => {
                let targets = self.libhmk_target_keys();
                let min_travel = if targets.is_empty() {
                    3.5
                } else {
                    targets.into_iter().map(|k| self.libhmk_key_travel(k)).fold(4.0f32, f32::min)
                };
                (0.10, (min_travel - 0.05).max(0.20), 0.05)
            }
            LibhmkField::RtDown | LibhmkField::RtUp => (0.05, 2.00, 0.05),
            LibhmkField::RgbBrightness => {
                let unlock = self.libhmk.as_ref().and_then(|s| s.rgb).is_some_and(|r| r.brightness_unlock);
                (0.0, if unlock { 100.0 } else { 70.0 }, 1.0)
            }
            LibhmkField::LayerOpacity | LibhmkField::LayerSpeed => (0.0, 100.0, 1.0),
            LibhmkField::LayerWidth => (1.0, 100.0, 1.0),
            LibhmkField::TapTerm => (80.0, 500.0, 10.0),
            LibhmkField::DksBottomOut => {
                let max_t = self
                    .selected_libhmk_keys()
                    .first()
                    .map(|&k| self.libhmk_key_travel(k as usize))
                    .unwrap_or(3.5);
                (1.50, (max_t - 0.15).max(1.60), 0.10)
            }
        }
    }

    pub fn libhmk_rt_is_split(&self) -> bool {
        if self.libhmk_rt_split {
            return true;
        }
        let Some(st) = &self.libhmk else { return false };
        let targets = self.libhmk_target_keys();
        targets.iter().any(|&k| {
            let a = st.actuation[k];
            a.rt_down > 0 && a.rt_up > 0 && a.rt_up != a.rt_down
        })
    }

    pub fn libhmk_field_val(&self, f: LibhmkField) -> Val {
        match f {
            LibhmkField::TapTerm => return Val::Same(self.libhmk_tap_term as f32),
            LibhmkField::DksBottomOut => return Val::Same(self.libhmk_dks_bottom_mm),
            _ => {}
        }
        let Some(st) = self.libhmk.as_ref() else { return Val::None };
        match f {
            LibhmkField::Actuation => {
                let targets = self.libhmk_target_keys();
                if targets.is_empty() {
                    return Val::None;
                }
                let mut iter = targets
                    .into_iter()
                    .map(|k| madctl::libhmk::display_mm_for(st.actuation[k].actuation_point, self.libhmk_key_travel(k)));
                let Some(first) = iter.next() else { return Val::None };
                let (lo, hi) = iter.fold((first, first), |(a, b), v| (a.min(v), b.max(v)));
                if draft::same_mm(lo, hi) { Val::Same(first) } else { Val::Mixed(lo, hi) }
            }
            LibhmkField::RtDown => {
                let targets = self.libhmk_target_keys();
                if targets.is_empty() {
                    return Val::None;
                }
                let mut iter = targets.into_iter().filter_map(|k| {
                    let d = st.actuation[k].rt_down;
                    (d > 0).then(|| madctl::libhmk::display_mm_for(d, self.libhmk_key_travel(k)))
                });
                let Some(first) = iter.next() else { return Val::Same(0.15) };
                let (lo, hi) = iter.fold((first, first), |(a, b), v| (a.min(v), b.max(v)));
                if draft::same_mm(lo, hi) { Val::Same(first) } else { Val::Mixed(lo, hi) }
            }
            LibhmkField::RtUp => {
                let targets = self.libhmk_target_keys();
                if targets.is_empty() {
                    return Val::None;
                }
                let mut iter = targets.into_iter().filter_map(|k| {
                    let a = st.actuation[k];
                    if a.rt_down == 0 {
                        return None;
                    }
                    let d = if a.rt_up > 0 { a.rt_up } else { a.rt_down };
                    Some(madctl::libhmk::display_mm_for(d, self.libhmk_key_travel(k)))
                });
                let Some(first) = iter.next() else { return Val::Same(0.15) };
                let (lo, hi) = iter.fold((first, first), |(a, b), v| (a.min(v), b.max(v)));
                if draft::same_mm(lo, hi) { Val::Same(first) } else { Val::Mixed(lo, hi) }
            }
            LibhmkField::RgbBrightness => {
                let Some(r) = st.rgb else { return Val::None };
                let cap = if r.brightness_unlock { 255u8 } else { madctl::libhmk::RGB_SOFT_CAP };
                Val::Same(((r.brightness.min(cap) as f32 / 255.0) * 100.0).round())
            }
            LibhmkField::LayerOpacity => {
                let l = st.layers[self.libhmk_rgb_layer.min(madctl::libhmk::RGB_MAX_LAYERS - 1)];
                Val::Same(((l.opacity as f32 / 255.0) * 100.0).round())
            }
            LibhmkField::LayerSpeed => {
                let l = st.layers[self.libhmk_rgb_layer.min(madctl::libhmk::RGB_MAX_LAYERS - 1)];
                Val::Same(((l.speed as f32 / 255.0) * 100.0).round())
            }
            LibhmkField::LayerWidth => {
                let l = st.layers[self.libhmk_rgb_layer.min(madctl::libhmk::RGB_MAX_LAYERS - 1)];
                Val::Same(((l.width.max(1) as f32 / 255.0) * 100.0).round().max(1.0))
            }
            LibhmkField::TapTerm | LibhmkField::DksBottomOut => unreachable!(),
        }
    }

    pub fn libhmk_field_value(&self, f: LibhmkField) -> Option<f32> {
        self.libhmk_field_val(f).thumb()
    }

    pub fn libhmk_set_field_local(&mut self, f: LibhmkField, raw_v: f32) -> bool {
        let (lo, hi, _) = self.libhmk_range(f);
        let v = raw_v.clamp(lo, hi);
        match f {
            LibhmkField::TapTerm => {
                self.libhmk_tap_term = ((v / 10.0).round() * 10.0).clamp(lo, hi) as u16;
                return false;
            }
            LibhmkField::DksBottomOut => {
                self.libhmk_dks_bottom_mm = ((v * 20.0).round() / 20.0).clamp(lo, hi);
                return false;
            }
            _ => {}
        }
        let targets = self.libhmk_target_keys();
        if matches!(f, LibhmkField::Actuation | LibhmkField::RtDown | LibhmkField::RtUp) && targets.is_empty() {
            return false;
        }
        let split = self.libhmk_rt_is_split();
        let slot = self.libhmk_rgb_layer.min(madctl::libhmk::RGB_MAX_LAYERS - 1);
        let travels: Vec<f32> = targets.iter().map(|&k| self.libhmk_key_travel(k)).collect();
        let Some(st) = self.libhmk.as_mut() else { return false };
        match f {
            LibhmkField::Actuation => {
                let snapped = ((v * 100.0).round() / 100.0).clamp(lo, hi);
                for (&k, &t_mm) in targets.iter().zip(travels.iter()) {
                    st.actuation[k].actuation_point = madctl::libhmk::mm_to_dist_for(snapped, t_mm).clamp(4, 254);
                }
                true
            }
            LibhmkField::RtDown => {
                let snapped = ((v * 100.0).round() / 100.0).clamp(lo, hi);
                let mut touched = false;
                for (&k, &t_mm) in targets.iter().zip(travels.iter()) {
                    // Never silently turn Rapid Trigger ON for keys that currently have RT disabled.
                    if st.actuation[k].rt_down > 0 {
                        let dist = madctl::libhmk::mm_to_dist_for(snapped, t_mm).max(3);
                        st.actuation[k].rt_down = dist;
                        if !split || st.actuation[k].rt_up == 0 {
                            st.actuation[k].rt_up = dist;
                        }
                        touched = true;
                    }
                }
                touched
            }
            LibhmkField::RtUp => {
                let snapped = ((v * 100.0).round() / 100.0).clamp(lo, hi);
                let mut touched = false;
                for (&k, &t_mm) in targets.iter().zip(travels.iter()) {
                    if st.actuation[k].rt_down > 0 {
                        st.actuation[k].rt_up = madctl::libhmk::mm_to_dist_for(snapped, t_mm).max(3);
                        touched = true;
                    }
                }
                touched
            }
            LibhmkField::RgbBrightness => {
                let Some(r) = st.rgb.as_mut() else { return false };
                let cap = if r.brightness_unlock { 255u8 } else { madctl::libhmk::RGB_SOFT_CAP };
                let b = ((v / 100.0) * 255.0).round().clamp(0.0, cap as f32) as u8;
                r.brightness = b;
                true
            }
            LibhmkField::LayerOpacity => {
                let b = ((v / 100.0) * 255.0).round().clamp(0.0, 255.0) as u8;
                st.layers[slot].opacity = b;
                if let Some(r) = st.rgb.as_mut() {
                    r.preset_id = 0xFF;
                }
                true
            }
            LibhmkField::LayerSpeed => {
                let b = ((v / 100.0) * 255.0).round().clamp(0.0, 255.0) as u8;
                st.layers[slot].speed = b;
                if let Some(r) = st.rgb.as_mut() {
                    r.preset_id = 0xFF;
                }
                true
            }
            LibhmkField::LayerWidth => {
                let b = ((v / 100.0) * 255.0).round().clamp(1.0, 255.0) as u8;
                st.layers[slot].width = b;
                if let Some(r) = st.rgb.as_mut() {
                    r.preset_id = 0xFF;
                }
                true
            }
            LibhmkField::TapTerm | LibhmkField::DksBottomOut => false,
        }
    }

    pub fn libhmk_step_field(&mut self, f: LibhmkField, dir: f32, _cx: &mut Context<Self>) {
        let is_editor = matches!(f, LibhmkField::TapTerm | LibhmkField::DksBottomOut);
        if !is_editor && (self.busy() || self.calibrating()) {
            return;
        }
        let (lo, hi, step) = self.libhmk_range(f);
        let before = self.libhmk.clone();
        if let Some(cur) = self.libhmk_field_value(f) {
            let is_mm_field = matches!(f, LibhmkField::Actuation | LibhmkField::RtDown | LibhmkField::RtUp);
            let target = if is_mm_field && step > 0.0 {
                let next = if dir > 0.0 {
                    (((cur + 1e-4) / step).floor() + 1.0) * step
                } else {
                    (((cur - 1e-4) / step).ceil() - 1.0) * step
                };
                ((next * 100.0).round() / 100.0).clamp(lo, hi)
            } else {
                cur + dir * step
            };
            let mut changed = self.libhmk_set_field_local(f, target);
            // Guarantee stepping up/down never gets stuck on the same raw u8 when not at a bound.
            if is_mm_field
                && ((dir > 0.0 && cur < hi - 1e-4) || (dir < 0.0 && cur > lo + 1e-4))
                && let (Some(prev), Some(now)) = (before.as_ref(), self.libhmk.as_ref())
                && now.settings_eq(prev)
            {
                let targets = self.libhmk_target_keys();
                let split = self.libhmk_rt_is_split();
                if !targets.is_empty()
                    && let Some(st) = self.libhmk.as_mut()
                {
                    let bump = |old: u8, min_d: u8, max_d: u8| -> u8 {
                        if dir > 0.0 { old.saturating_add(1).min(max_d) } else { old.saturating_sub(1).max(min_d) }
                    };
                    match f {
                        LibhmkField::Actuation => {
                            for &k in &targets {
                                st.actuation[k].actuation_point = bump(st.actuation[k].actuation_point, 4, 254);
                            }
                            changed = true;
                        }
                        LibhmkField::RtDown => {
                            for &k in &targets {
                                if st.actuation[k].rt_down > 0 {
                                    let d = bump(st.actuation[k].rt_down, 3, 255);
                                    st.actuation[k].rt_down = d;
                                    if !split || st.actuation[k].rt_up == 0 {
                                        st.actuation[k].rt_up = d;
                                    }
                                    changed = true;
                                }
                            }
                        }
                        LibhmkField::RtUp => {
                            for &k in &targets {
                                if st.actuation[k].rt_down > 0 {
                                    let cur_up = if st.actuation[k].rt_up > 0 { st.actuation[k].rt_up } else { st.actuation[k].rt_down };
                                    st.actuation[k].rt_up = bump(cur_up, 3, 255);
                                    changed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if changed
                && let (Some(prev), Some(now)) = (before, self.libhmk.as_ref())
                && !now.settings_eq(&prev)
            {
                self.push_libhmk_undo(prev);
            }
        }
    }

    pub fn libhmk_start_slider(&mut self, f: LibhmkField, vertical: bool, pos: gpui::Point<Pixels>) {
        let is_editor = matches!(f, LibhmkField::TapTerm | LibhmkField::DksBottomOut);
        if !is_editor && (self.busy() || self.calibrating()) {
            return;
        }
        if matches!(f, LibhmkField::Actuation | LibhmkField::RtDown | LibhmkField::RtUp) && !self.libhmk_has_selection() {
            return;
        }
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.accent_hex_editing = None;
        if !is_editor {
            self.libhmk_drag_base = self.libhmk.clone();
        }
        self.libhmk_slider = Some((f, vertical));
        self.libhmk_slider_from_mouse(pos);
    }

    pub fn libhmk_slider_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some((f, vertical)) = self.libhmk_slider else { return };
        let Some(b) = self.libhmk_slider_bounds.borrow().get(&f).copied() else { return };
        let frac = if vertical {
            (f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0)).clamp(0.0, 1.0)
        } else {
            (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0)
        };
        let (lo, hi, step) = self.libhmk_range(f);
        let raw = lo + frac * (hi - lo);
        let snapped = if f.is_int() {
            (raw / step).round() * step
        } else {
            (raw * 100.0).round() / 100.0
        };
        let _ = self.libhmk_set_field_local(f, snapped);
    }

    pub fn libhmk_start_num_editing(&mut self, f: LibhmkField) {
        let is_editor = matches!(f, LibhmkField::TapTerm | LibhmkField::DksBottomOut);
        if !is_editor && (self.busy() || self.calibrating()) {
            return;
        }
        if matches!(f, LibhmkField::Actuation | LibhmkField::RtDown | LibhmkField::RtUp) && !self.libhmk_has_selection() {
            return;
        }
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        let text = self
            .libhmk_field_val(f)
            .get()
            .map(|v| if f.is_int() { format!("{v:.0}") } else { format!("{v:.2}") })
            .unwrap_or_default();
        self.libhmk_num_editing = Some((f, text));
    }

    fn commit_libhmk_num_editing(&mut self, _cx: &mut Context<Self>) {
        let before = self.libhmk.clone();
        if let Some((f, text)) = self.libhmk_num_editing.take() {
            let is_editor = matches!(f, LibhmkField::TapTerm | LibhmkField::DksBottomOut);
            if !is_editor && (self.busy() || self.calibrating()) {
                return;
            }
            if let Ok(v) = text.replace(',', ".").trim().parse::<f32>()
                && self.libhmk_set_field_local(f, v)
                && let (Some(prev), Some(now)) = (before, self.libhmk.as_ref())
                && !now.settings_eq(&prev)
            {
                self.push_libhmk_undo(prev);
            }
        }
    }

    pub fn libhmk_active_color(&self) -> RgbColor {
        let Some(st) = &self.libhmk else { return self.libhmk_paint_color };
        let layer = st.layers[self.libhmk_rgb_layer.min(madctl::libhmk::RGB_MAX_LAYERS - 1)];
        match self.libhmk_color_slot {
            LibhmkColorSlot::BaseA => st.rgb.map(|r| r.base_color_a).unwrap_or(self.libhmk_paint_color),
            LibhmkColorSlot::BaseB => st.rgb.map(|r| r.base_color_b).unwrap_or(self.libhmk_paint_color),
            LibhmkColorSlot::PaintBrush => self.libhmk_paint_color,
            LibhmkColorSlot::LayerA => layer.color_a,
            LibhmkColorSlot::LayerB => layer.color_b,
        }
    }

    pub fn libhmk_sync_hsv_from_status(&mut self) {
        let c = self.libhmk_active_color();
        let (h, s, v) = rgb_to_hsv(Rgb::new(c.r, c.g, c.b));
        // Preserve the user's hue cursor when black/white/grey is committed.
        if s < 1e-4 || v < 1e-4 {
            self.libhmk_hsv = (self.libhmk_hsv.0, s, v);
        } else {
            self.libhmk_hsv = (h, s, v);
        }
    }

    pub fn libhmk_select_color_slot(&mut self, slot: LibhmkColorSlot) {
        self.libhmk_color_slot = slot;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.libhmk_sync_hsv_from_status();
    }

    pub fn libhmk_set_active_color_local(&mut self, c: RgbColor, sync_hsv: bool) -> bool {
        if sync_hsv {
            self.libhmk_hsv = rgb_to_hsv(Rgb::new(c.r, c.g, c.b));
        }
        let slot = self.libhmk_color_slot;
        let layer_idx = self.libhmk_rgb_layer.min(madctl::libhmk::RGB_MAX_LAYERS - 1);
        match slot {
            LibhmkColorSlot::PaintBrush => {
                self.libhmk_paint_color = c;
                if !self.selected.is_empty()
                    && let Some(st) = self.libhmk.as_mut()
                {
                    for (led_idx, pk) in LAYOUT.iter().enumerate() {
                        if led_idx < RGB_LED_COUNT {
                            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                            if self.selected.contains(&m_idx) {
                                st.per_key[led_idx] = c;
                            }
                        }
                    }
                    if let Some(r) = st.rgb.as_mut() {
                        r.base_mode = 3;
                        r.preset_id = 0xFF;
                    }
                    return true;
                }
                false
            }
            LibhmkColorSlot::BaseA => {
                let Some(r) = self.libhmk.as_mut().and_then(|st| st.rgb.as_mut()) else { return false };
                r.base_color_a = c;
                if r.base_mode == 1 {
                    r.base_color_b = c;
                }
                r.preset_id = 0xFF;
                true
            }
            LibhmkColorSlot::BaseB => {
                let Some(r) = self.libhmk.as_mut().and_then(|st| st.rgb.as_mut()) else { return false };
                r.base_color_b = c;
                r.preset_id = 0xFF;
                true
            }
            LibhmkColorSlot::LayerA => {
                let Some(st) = self.libhmk.as_mut() else { return false };
                st.layers[layer_idx].color_a = c;
                if let Some(r) = st.rgb.as_mut() {
                    r.preset_id = 0xFF;
                }
                true
            }
            LibhmkColorSlot::LayerB => {
                let Some(st) = self.libhmk.as_mut() else { return false };
                st.layers[layer_idx].color_b = c;
                if let Some(r) = st.rgb.as_mut() {
                    r.preset_id = 0xFF;
                }
                true
            }
        }
    }

    pub fn libhmk_pick_swatch(&mut self, c: RgbColor, _cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        let before = self.libhmk.clone();
        if self.libhmk_set_active_color_local(c, true)
            && let (Some(prev), Some(now)) = (before, self.libhmk.as_ref())
            && !now.settings_eq(&prev)
        {
            self.push_libhmk_undo(prev);
        }
    }

    pub fn libhmk_start_color_drag(&mut self, part: ColorPart, pos: gpui::Point<Pixels>) {
        if self.busy() || self.calibrating() {
            return;
        }
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.accent_hex_editing = None;
        self.libhmk_drag_base = self.libhmk.clone();
        self.libhmk_color_drag = Some(part);
        self.libhmk_color_from_mouse(pos);
    }

    pub fn libhmk_color_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some(part) = self.libhmk_color_drag else { return };
        let Some(b) = self.libhmk_color_bounds.borrow().get(&part).copied() else { return };
        let fx = (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
        let fy = (f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0)).clamp(0.0, 1.0);
        let (mut h, mut s, mut v) = self.libhmk_hsv;
        match part {
            ColorPart::Sv => {
                s = fx;
                v = 1.0 - fy;
            }
            ColorPart::Hue => {
                h = fx * 359.5;
                if s < 0.01 && v < 0.01 {
                    s = 1.0;
                    v = 1.0;
                }
            }
        }
        self.libhmk_hsv = (h, s, v);
        let rgb_val = hsv_to_rgb(h, s, v);
        let c = RgbColor::new(rgb_val.r, rgb_val.g, rgb_val.b);
        let _ = self.libhmk_set_active_color_local(c, false);
    }

    pub fn libhmk_pick_eyedropper(&mut self) {
        let Some(st) = &self.libhmk else { return };
        let sel = self.selected_libhmk_keys();
        if let Some(&k) = sel.first()
            && (k as usize) < RGB_LED_COUNT
        {
            let c = st.per_key[k as usize];
            self.libhmk_paint_color = c;
            self.libhmk_color_slot = LibhmkColorSlot::PaintBrush;
            self.libhmk_hsv = rgb_to_hsv(Rgb::new(c.r, c.g, c.b));
        }
    }

    pub fn libhmk_start_hex_editing(&mut self) {
        self.libhmk_num_editing = None;
        self.libhmk_rgb_editing = None;
        let c = self.libhmk_active_color();
        self.libhmk_hex_editing = Some(format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b));
    }

    fn commit_libhmk_hex_editing(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.libhmk_hex_editing.take()
            && let Ok(c) = text.parse::<Rgb>()
        {
            self.libhmk_pick_swatch(RgbColor::new(c.r, c.g, c.b), cx);
        }
    }

    pub fn libhmk_start_rgb_editing(&mut self, chan: u8) {
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        let c = self.libhmk_active_color();
        let val = match chan {
            0 => c.r,
            1 => c.g,
            _ => c.b,
        };
        self.libhmk_rgb_editing = Some((chan, val.to_string()));
    }

    fn commit_libhmk_rgb_editing(&mut self, cx: &mut Context<Self>) {
        if let Some((chan, text)) = self.libhmk_rgb_editing.take()
            && let Ok(val) = text.trim().parse::<u16>()
        {
            let v = val.min(255) as u8;
            let mut c = self.libhmk_active_color();
            match chan {
                0 => c.r = v,
                1 => c.g = v,
                _ => c.b = v,
            }
            self.libhmk_pick_swatch(c, cx);
        }
    }

    /// Open native Windows file picker to import and verify a user-supplied Stock HE 1.01 `.bin`,
    /// saving it into `%APPDATA%\Leiifa60-HE\firmware\stock.bin` so the app never needs bundled vendor binaries.
    pub fn import_stock_firmware(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        let Some(src) = pick_firmware_bin_file() else {
            return;
        };
        match FirmwareSlot::StockHe101.import_verified(&src) {
            Ok((dst, parsed)) => {
                self.refresh_fw_slot_paths();
                self.toast(
                    false,
                    "Stock firmware saved to app",
                    vec![
                        format!("Verified Stock HE v{} ({} pages).", parsed.version_string(), parsed.page_count()),
                        format!("Saved locally at {}.", dst.display()),
                    ],
                    cx,
                );
                cx.notify();
            }
            Err(e) => {
                self.toast(
                    true,
                    "Invalid Stock firmware image",
                    vec![format!("{e:#}")],
                    cx,
                );
            }
        }
    }

    /// Snapshot the user's current Stock HE 1.01 settings into `%APPDATA%\Leiifa60-HE\backups\stock-default.json`
    /// so switching back to Stock restores their own default configuration.
    pub fn save_stock_default_config(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() || self.conn.usb_mode != UsbMode::StockHe101 {
            return;
        }
        let backup_path = iap::app_default_stock_backup_path();
        self.fw_task = Some(self.worker.spawn_raw(move |kb_slot, _| {
            let kb = kb_slot.as_mut().ok_or_else(|| anyhow::anyhow!("Stock keyboard not connected"))?;
            let b = madctl::backup::read_all(kb)?;
            if let Some(parent) = backup_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&backup_path, serde_json::to_string_pretty(&b)?)?;
            Ok(format!("Saved default Stock config to {}.", backup_path.display()))
        }));
        cx.notify();
    }

    /// Verify the chosen firmware image & power safety offline, then open the
    /// explicit confirmation modal (`Dialog::FlashFirmware`). Writes nothing!
    pub fn ask_flash_firmware(&mut self, slot: FirmwareSlot, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() {
            return;
        }
        let Some(path) = slot.locate() else {
            self.toast(
                true,
                "Firmware file not found",
                vec![if slot == FirmwareSlot::StockHe101 {
                    "Click \"Import Stock .bin…\" to load and verify your official MAD60 HE V2 stock firmware.".to_string()
                } else {
                    format!("Expected {}", slot.default_rel_path())
                }],
                cx,
            );
            return;
        };
        let power = match iap::check_power_safety() {
            Ok(msg) => msg,
            Err(e) => {
                self.toast(true, "Power safety check failed", vec![format!("{e:#}")], cx);
                return;
            }
        };
        match iap::parse_and_verify_file(&path, slot.is_custom()) {
            Ok(parsed) => {
                self.fw_confirm = Some((slot, parsed, power));
                self.open_dialog(Dialog::FlashFirmware);
                cx.notify();
            }
            Err(e) => {
                self.toast(
                    true,
                    "Firmware image failed safety verification",
                    vec![format!("{e:#}")],
                    cx,
                );
            }
        }
    }

    /// Execute the confirmed firmware switch on the background USB thread.
    pub fn confirm_flash_firmware(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        let Some((slot, parsed, _power)) = self.fw_confirm.take() else {
            return;
        };
        if self.busy() || self.calibrating() {
            return;
        }
        let prog = self.fw_progress.clone();
        *prog.lock().unwrap_or_else(|e| e.into_inner()) = Some("Preparing safe USB flash…".into());
        self.fw_task = Some(self.worker.spawn_raw(move |kb_slot, wake| {
            let set_prog = |msg: &str| {
                *prog.lock().unwrap_or_else(|e| e.into_inner()) = Some(msg.to_string());
                wake();
            };

            // 0. Re-verify power safety & acquire Windows sleep lock BEFORE jumping to bootloader
            //    (so a low battery or sleep event can never strand the board in IAP mode).
            let power_msg = iap::check_power_safety()?;
            set_prog(&format!("Power safety verified ({power_msg})…"));
            let _no_sleep = iap::SleepInhibitor::acquire();

            let backup_path = iap::app_default_stock_backup_path();
            let legacy_backup_path = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("backups").join("auto-pre-flash.json")))
                .unwrap_or_else(|| std::path::PathBuf::from("backups").join("auto-pre-flash.json"));
            let mut backup_warning: Option<String> = None;

            // 1. If currently on Stock HE 1.01, auto-save the user's default Stock config into the app first!
            if let Some(kb) = kb_slot.as_mut() {
                set_prog("Saving your default Stock HE 1.01 configuration to app…");
                match madctl::backup::read_all(kb)
                    .and_then(|b| {
                        if let Some(parent) = backup_path.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        let json = serde_json::to_string_pretty(&b)?;
                        std::fs::write(&backup_path, json)?;
                        Ok(())
                    })
                {
                    Ok(()) => {}
                    Err(e) => {
                        backup_warning = Some(format!("Warning: default Stock config backup failed ({e:#})."));
                    }
                }
            }
            // Drop any open stock HID handle before entering bootloader
            *kb_slot = None;

            // 2. Enter DuckBread IAP bootloader (373B:210D)
            set_prog("Switching keyboard into DuckBread IAP bootloader (373B:210D)…");
            iap::enter_duckbread_iap()?;
            iap::wait_for_iap(Duration::from_secs(8))?;

            // 3. Flash verified image (bootloader 0x08000000 untouched)
            iap::flash_iap_with_progress(&parsed, |msg| set_prog(msg))?;
            if slot == FirmwareSlot::CustomLibhmk {
                save_custom_fw_version(&parsed.version_string());
            }

            // 4. Wait for USB re-enumeration
            set_prog("Waiting for keyboard to come back online…");
            std::thread::sleep(Duration::from_secs(3));

            // 5. If switching back to Stock HE 1.01, auto-restore the user's saved default config
            let mut note = format!(
                "Flashed {} ({} pages) cleanly.",
                slot.title(),
                parsed.page_count()
            );
            if let Some(warn) = backup_warning {
                note.push(' ');
                note.push_str(&warn);
            }
            let restore_path = if backup_path.is_file() {
                Some(backup_path.clone())
            } else if legacy_backup_path.is_file() {
                Some(legacy_backup_path)
            } else {
                None
            };
            if slot == FirmwareSlot::StockHe101
                && let Some(restore_path) = restore_path
            {
                set_prog("Restoring your saved default Stock HE 1.01 configuration…");
                let deadline = Instant::now() + Duration::from_secs(10);
                let mut restored = false;
                let mut last_err = String::new();
                while Instant::now() < deadline {
                    match std::fs::read_to_string(&restore_path)
                        .map_err(anyhow::Error::from)
                        .and_then(|raw| Ok(serde_json::from_str::<madctl::backup::Backup>(&raw)?))
                        .and_then(|b| {
                            let mut kb = madctl::device::Keyboard::open()?;
                            let he = proto::he_version(&mut kb)?;
                            let caps = madctl::features::firmware::capabilities(&he);
                            madctl::backup::write_all(&mut kb, &caps, &b)?;
                            Ok(())
                        })
                    {
                        Ok(()) => {
                            restored = true;
                            break;
                        }
                        Err(e) => {
                            last_err = format!("{e:#}");
                            std::thread::sleep(Duration::from_millis(500));
                        }
                    }
                }
                if restored {
                    note.push_str(&format!(" Default config restored from {}.", restore_path.display()));
                } else {
                    note.push_str(&format!(" Auto-restore skipped/failed ({last_err})."));
                }
            }
            Ok(note)
        }));
        cx.notify();
    }

    /// A calibration is running or being started/finished: nothing else may write.
    pub fn calibrating(&self) -> bool {
        self.calib.is_some()
            || self.cal_start_task.is_some()
            || self.cal_finish_task.is_some()
            || self.libhmk_cal.is_some()
    }

    /// Writes are allowed right now (connected, firmware checked or override on).
    pub fn can_write(&self) -> bool {
        self.conn.connected && (!self.conn.unverified() || self.conn.override_unverified)
    }

    pub fn refresh_fw_slot_paths(&mut self) {
        self.fw_slot_paths = [FirmwareSlot::StockHe101.locate(), FirmwareSlot::CustomLibhmk.locate()];
    }

    pub fn reconnect(&mut self, cx: &mut Context<Self>) {
        if self.calibrating() || self.flashing() {
            return;
        }
        self.libhmk_fetch_failed = false;
        self.refresh_fw_slot_paths();
        let _ = self.worker.reconnect();
        cx.notify();
    }

    pub fn set_override(&mut self, on: bool) {
        self.worker.set_override_unverified(on);
        self.conn.override_unverified = on;
    }

    pub fn set_page(&mut self, p: Page) {
        if p != self.page {
            // the sidebar highlight slides within one menu; a new menu just shows it
            self.nav_from = (p.rail() == self.page.rail()).then(|| pages::nav_index(self.page));
            self.nav_anim += 1;
            self.page_anim += 1;
            self.help_hover = None;
            self.help_pinned = None;
        }
        self.page = p;
        if p == Page::General {
            self.refresh_fw_slot_paths();
        }
        if p == Page::Backups {
            self.refresh_backups();
        }
        self.drag = None;
        self.libhmk_clear_drag();
        if self.slider.take().is_some() || self.color_drag.take().is_some() {
            self.drafts.end_group();
        }
        let ended_hmk = self.libhmk_slider.take().is_some() || self.libhmk_color_drag.take().is_some();
        if ended_hmk
            && let Some(base) = self.libhmk_drag_base.take()
            && let Some(now) = self.libhmk.as_ref()
            && !now.settings_eq(&base)
        {
            self.push_libhmk_undo(base);
        } else {
            self.libhmk_drag_base = None;
        }
        self.libhmk_confirm_action = None;
        self.backup_confirm = None;
        self.editing = None;
        self.hex_editing = None;
        self.rgb_editing = None;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.accent_hex_editing = None;
        self.commit_profile_rename();
        self.profile_icon_picker_open = false;
        self.profile_menu_open = false;
        self.compact_tooltip = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        self.remap_search_active = false;
        self.libhmk_remap_search_active = false;
        self.adv_key_search_active = false;
        self.macro_delay_edit = None;
        self.sync_live();
    }

    // ------------------------------------------------------------ toasts

    pub fn toast(&mut self, error: bool, title: impl Into<String>, lines: Vec<String>, cx: &mut Context<Self>) {
        let id = self.next_toast;
        self.next_toast += 1;
        self.toasts.push(Toast { id, error, title: title.into(), lines: lines.into_iter().filter(|l| !l.is_empty()).collect() });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        if !error {
            // success fades on its own; errors stay until closed
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let _ = this.update(cx, |s, cx| {
                    s.toasts.retain(|t| t.id != id);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub fn close_toast(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    // ------------------------------------------------------------ apply

    /// Start writing the change list (after the review dialog).
    pub fn apply(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        if self.calibrating() {
            self.toast(true, "Calibration is running", vec!["Finish it first; nothing was written.".into()], cx);
            return;
        }
        let Some(plan) = self.drafts.plan() else { return };
        if !self.conn.connected {
            self.toast(true, "Keyboard not connected", vec!["Nothing was written.".into()], cx);
            return;
        }
        self.apply_task = Some(self.worker.spawn(move |kb, caps| draft::apply(kb, caps, &plan)));
        cx.notify();
    }

    fn apply_done(&mut self, report: ApplyReport, cx: &mut Context<Self>) {
        self.drafts.applied(&report);
        self.sync_main_hsv(false);
        for r in &report.areas {
            match &r.status {
                Status::Written => {}
                Status::Mismatch(lines) => {
                    self.toast(true, format!("{}: the keyboard stored something else", r.area.name()), lines.clone(), cx)
                }
                Status::Changed(lines) => {
                    let mut l = vec!["It changed since it was read, so this part wasn't written. Your edits are kept; check them and Apply again.".to_string()];
                    l.extend(lines.iter().take(4).cloned());
                    self.toast(true, format!("{}: not written", r.area.name()), l, cx)
                }
                Status::Failed(e) => self.toast(true, format!("{}: not written", r.area.name()), vec![e.clone()], cx),
            }
        }
        let ok: Vec<&str> = report.areas.iter().filter(|r| r.status == Status::Written).map(|r| r.area.name()).collect();
        if !ok.is_empty() {
            self.toast(false, "Saved to the keyboard", vec![format!("{}: read back and matches.", ok.join(", "))], cx);
        }
        if report.after.is_none() {
            self.toast(true, "Couldn't read the keyboard back", vec!["Check the values before writing again.".into()], cx);
        }
    }

    // ------------------------------------------------------------ switches + calibration

    /// Give the selected keys switch type `t` (a draft; Apply writes it).
    pub fn set_switch_type(&mut self, t: u8) {
        if self.selected.is_empty() || self.calibrating() {
            return;
        }
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| draft::set_switch_type(d, &keys, t));
    }

    /// Switch type the selected keys share in the draft (`None` if mixed or none selected).
    pub fn sel_switch_same(&self) -> Option<u8> {
        let t = self.sel_types();
        let f = *t.first()?;
        t.iter().all(|&x| x == f).then_some(f)
    }

    /// Selected keys whose switch type isn't written yet (calibrate after Apply).
    pub fn unapplied_switch_keys(&self) -> Vec<usize> {
        match (self.stored(), self.draft()) {
            (Some(s), Some(d)) => self.cal_keys().into_iter().filter(|&i| s.switch_types[i] != d.switch_types[i]).collect(),
            _ => Vec::new(),
        }
    }

    /// Keys "Calibrate" is for: the selection, or every key when none are selected.
    pub fn cal_keys(&self) -> BTreeSet<usize> {
        if self.selected.is_empty() { all_keys() } else { self.selected.clone() }
    }

    /// Ask before starting (the dialog explains there's no cancel).
    pub fn ask_calibrate(&mut self) {
        if self.calibrating() || self.busy() {
            return;
        }
        self.cal_targets = self.cal_keys();
        self.open_dialog(Dialog::Calibrate);
    }

    /// Show a dialog (fades in).
    pub fn open_dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.dlg_anim += 1;
        self.help_pinned = None;
    }

    /// Start calibration on the keyboard (after the dialog). A write: the
    /// firmware gate runs inside the job, like the CLI's `calibrate`.
    pub fn start_calibration(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        if self.calibrating() || !self.conn.connected {
            return;
        }
        self.cal_start_task = Some(self.worker.spawn(|kb, caps| {
            caps.require(caps.calibration, "Calibration")?;
            proto::calibration_start(kb)
        }));
        cx.notify();
    }

    /// "Finish and save": the keyboard stores what it measured, then the
    /// calibrated flags are read back (the same steps as the CLI and old window).
    pub fn finish_calibration(&mut self, cx: &mut Context<Self>) {
        if self.calib.is_none() || self.cal_finish_task.is_some() {
            return;
        }
        if self.calib.as_ref().is_some_and(|c| c.preview) {
            self.calib = None;
            self.worker.set_live_gap(None);
            self.sync_live();
            self.toast(false, "Preview closed", vec!["Nothing was sent to the keyboard.".into()], cx);
            return;
        }
        self.cal_finish_task = Some(self.worker.spawn(|kb, caps| {
            caps.require(caps.calibration, "Calibration")?;
            // waits CALIBRATION_FINISH_WAIT_MS inside, like the web app
            proto::calibration_finish(kb)?;
            proto::calibration_status(kb)
        }));
        cx.notify();
    }

    fn calibration_done(&mut self, status: Vec<u8>, cx: &mut Context<Self>) {
        let Some(c) = self.calib.take() else { return };
        self.worker.set_live_gap(None);
        self.sync_live();
        self.swing = SwingMeter::new(); // readings from before calibration no longer apply
        let not_cal: Vec<usize> = c.progress.targets.iter().copied().filter(|&i| status.get(i).is_none_or(|&b| b == 0)).collect();
        let left = c.progress.left();
        let n = c.progress.targets.len();
        let names = |v: &[usize]| v.iter().take(8).map(|&i| draft::key_name(i)).collect::<Vec<_>>().join(", ");
        let all_cal = LAYOUT.iter().filter(|k| status.get(proto::key_index(k.row as usize, k.col as usize)).is_some_and(|&b| b != 0)).count();
        self.cal_status = Some(status);
        let mut lines = vec![format!("The keyboard reports {all_cal} of {} keys calibrated.", LAYOUT.len())];
        if !left.is_empty() {
            lines.push(format!("Not pressed fully: {}. Calibrate those again.", names(&left)));
        }
        if not_cal.is_empty() && left.is_empty() {
            self.toast(false, format!("Calibration saved for {n} {}", if n == 1 { "key" } else { "keys" }), lines, cx);
        } else {
            if !not_cal.is_empty() {
                lines.push(format!("Not calibrated: {}.", names(&not_cal)));
            }
            self.toast(true, "Calibration saved, but check these keys", lines, cx);
        }
    }

    // ------------------------------------------------------------ values

    pub fn stored(&self) -> Option<&Perf> {
        self.drafts.stored()
    }

    pub fn draft(&self) -> Option<&Perf> {
        self.drafts.draft()
    }

    pub fn competitive(&self) -> bool {
        self.draft().is_some_and(|d| d.competitive)
    }

    /// Switch type per matrix position, from the draft (so limits follow a
    /// switch change you haven't applied yet).
    pub fn types(&self) -> Option<&[u8]> {
        self.draft().map(|d| d.switch_types.as_slice())
    }

    fn sel_types(&self) -> Vec<u8> {
        match self.types() {
            Some(t) => self.selected.iter().map(|&i| t[i]).collect(),
            None => Vec::new(),
        }
    }

    /// Switch type shown for the selection (the first selected key's, or the factory type).
    pub fn sel_switch(&self) -> u8 {
        self.sel_types().first().copied().unwrap_or(perf::MODEL_SWITCH_TYPE)
    }

    /// (min, max, step) for a field, from the selected keys' switches and Competitive mode.
    pub fn range(&self, f: Field) -> (f32, f32, f32) {
        let comp = self.competitive();
        let lims: Vec<TravelLimits> = self.sel_types().iter().map(|&t| TravelLimits::for_switch(t, comp)).collect();
        let lim0 = TravelLimits::web_default(comp);
        match f {
            Field::Actuation => {
                let max = lims.iter().map(|l| l.limit).fold(f32::MAX, f32::min);
                (lim0.travel_min, if max == f32::MAX { lim0.limit } else { max }, lim0.travel_step)
            }
            Field::RtPress | Field::RtRelease => {
                let max = lims.iter().map(|l| l.rt_cap()).fold(f32::MAX, f32::min);
                (lim0.rt_min, if max == f32::MAX { lim0.rt_cap() } else { max }, lim0.rt_step)
            }
            Field::DzTop | Field::DzBottom => (perf::DEADZONE_MIN_MM, perf::DEADZONE_MAX_MM, perf::DEADZONE_STEP_MM),
            Field::LightBrightness | Field::LightSpeed => (1.0, 100.0, 1.0),
        }
    }

    pub fn per_key(f: Field) -> bool {
        matches!(f, Field::Actuation | Field::RtPress | Field::RtRelease)
    }

    fn read_field(p: &Perf, f: Field, i: usize) -> f32 {
        match f {
            Field::Actuation => p.actuation[i],
            Field::RtPress => p.rt[i].press,
            Field::RtRelease => p.rt[i].release,
            Field::DzTop => p.deadzone.top,
            Field::DzBottom => p.deadzone.bottom,
            Field::LightBrightness => lighting::brightness_percent(p.light.brightness).clamp(1, 100) as f32,
            Field::LightSpeed => lighting::speed_percent(p.light.speed).clamp(1, 100) as f32,
        }
    }

    pub fn value(&self, f: Field) -> Val {
        let Some(d) = self.draft() else { return Val::None };
        if !Self::per_key(f) {
            return Val::Same(Self::read_field(d, f, 0));
        }
        let vals: Vec<f32> = self.selected.iter().map(|&i| Self::read_field(d, f, i)).collect();
        let Some(&first) = vals.first() else { return Val::None };
        let (lo, hi) = vals.iter().fold((first, first), |(a, b), &v| (a.min(v), b.max(v)));
        if draft::same_mm(lo, hi) { Val::Same(first) } else { Val::Mixed(lo, hi) }
    }

    pub fn field_enabled(&self, f: Field) -> bool {
        let Some(d) = self.draft() else { return false };
        match f {
            Field::LightBrightness => !self.light_locked && d.light.effect.info().is_none_or(|i| i.uses_brightness),
            Field::LightSpeed => !self.light_locked && d.light.effect.info().is_some_and(|i| i.uses_speed),
            _ => !Self::per_key(f) || !self.selected.is_empty(),
        }
    }

    /// Set a field for the selected keys (or the whole keyboard). Snaps to the
    /// step and clamps to the range; the draft only, nothing is sent.
    pub fn set_field(&mut self, f: Field, v: f32) {
        if !self.field_enabled(f) {
            return;
        }
        let (lo, hi, step) = self.range(f);
        if f.is_percent() {
            let pct = (v.round().clamp(lo, hi)) as u8;
            match f {
                Field::LightBrightness => {
                    let raw = if pct >= 100 {
                        lighting::BRIGHTNESS_MAX
                    } else {
                        lighting::brightness_from_percent(pct).unwrap_or(lighting::BRIGHTNESS_MIN)
                    };
                    self.drafts.edit(|d| d.light.brightness = raw);
                }
                Field::LightSpeed => {
                    let raw = lighting::speed_from_percent(pct).unwrap_or(lighting::SPEED_MIN);
                    self.drafts.edit(|d| d.light.speed = raw);
                }
                _ => {}
            }
            return;
        }
        let v = perf::snap_to_step(v.clamp(lo, hi), step).clamp(lo, hi);
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        let split = self.rt_split();
        self.drafts.edit(|d| match f {
            Field::Actuation => keys.iter().for_each(|&i| d.actuation[i] = v),
            Field::RtPress => keys.iter().for_each(|&i| {
                d.rt[i].press = v;
                if !split {
                    d.rt[i].release = v;
                }
            }),
            Field::RtRelease => keys.iter().for_each(|&i| d.rt[i].release = v),
            Field::DzTop => d.deadzone.top = v,
            Field::DzBottom => d.deadzone.bottom = v,
            Field::LightBrightness | Field::LightSpeed => {}
        });
    }

    pub fn step_field(&mut self, f: Field, dir: f32) {
        let (_, _, step) = self.range(f);
        if let Some(v) = self.value(f).thumb() {
            self.set_field(f, v + dir * step);
        }
    }

    /// Rapid trigger on/off for the selection (`None` = mixed).
    pub fn rt_on(&self) -> Option<bool> {
        let d = self.draft()?;
        let v: Vec<bool> = self.selected.iter().map(|&i| d.rt[i].on).collect();
        let f = *v.first()?;
        v.iter().all(|&x| x == f).then_some(f)
    }

    pub fn rt_on_count(&self) -> usize {
        self.draft().map_or(0, |d| all_keys().iter().filter(|&&i| d.rt[i].on).count())
    }

    pub fn set_rt_on(&mut self, on: bool) {
        if self.selected.is_empty() {
            return;
        }
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| keys.iter().for_each(|&i| d.rt[i].on = on));
    }

    /// Separate press and release distances shown?
    pub fn rt_split(&self) -> bool {
        self.split_ui
            || self.draft().is_some_and(|d| self.selected.iter().any(|&i| !draft::same_mm(d.rt[i].press, d.rt[i].release)))
    }

    pub fn set_rt_split(&mut self, on: bool) {
        self.split_ui = on;
        if !on {
            // one distance for both: release follows press
            let keys: Vec<usize> = self.selected.iter().copied().collect();
            self.drafts.edit(|d| {
                keys.iter().for_each(|&i| {
                    let p: Rt = d.rt[i];
                    d.rt[i].release = p.press;
                })
            });
        }
    }

    pub fn set_competitive(&mut self, on: bool) {
        self.drafts.edit(|d| d.competitive = on);
    }

    pub fn set_false_touch(&mut self, on: bool) {
        self.drafts.edit(|d| d.false_touch = on);
    }

    pub fn undo(&mut self) {
        self.drafts.undo();
        self.sync_main_hsv(false);
    }

    pub fn redo(&mut self) {
        self.drafts.redo();
        self.sync_main_hsv(false);
    }

    pub fn revert(&mut self) {
        self.drafts.revert();
        self.sync_main_hsv(false);
    }

    // ------------------------------------------------------------ lighting

    /// Keep the Main colour picker's HSV cursor synced with the draft.
    /// The keyboard returns `light.color` darkened through `CIE1931_CURVE` at
    /// the active brightness (e.g. `#272727` for white at 59 %), so we lift
    /// read-backs to full value for display, while preserving the user's exact
    /// picker colour whenever it already maps to the same firmware read-back.
    pub fn sync_main_hsv(&mut self, force_lift: bool) {
        if let Some(d) = self.draft() {
            let cur = hsv_to_rgb(self.main_hsv.0, self.main_hsv.1, self.main_hsv.2);
            let cur_matches = !force_lift
                && (cur == d.light.color
                    || (d.light.effect != Effect::Off
                        && lighting::LightInfo { color: cur, ..d.light }.expected_readback(None).color == d.light.color));
            if !cur_matches {
                self.main_hsv = rgb_to_hsv(d.light.color.full_value());
            }
        }
    }

    pub fn set_light_effect(&mut self, effect: Effect) {
        if self.light_locked {
            return;
        }
        self.drafts.edit(|d| d.light.effect = effect);
    }

    pub fn set_light_color(&mut self, c: Rgb) {
        if self.light_locked {
            return;
        }
        self.main_hsv = rgb_to_hsv(c);
        self.drafts.edit(|d| d.light.color = c);
    }

    pub fn set_paint_color(&mut self, c: Rgb, apply_to_selected: bool) {
        self.paint_color = c;
        self.paint_hsv = rgb_to_hsv(c);
        if apply_to_selected && !self.selected.is_empty() && !self.light_locked {
            self.paint_selected(c);
        }
    }

    pub fn paint_selected(&mut self, c: Rgb) {
        if self.selected.is_empty() || self.light_locked {
            return;
        }
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| draft::set_custom_color(d, &keys, c));
    }

    pub fn pick_color_from_selected(&mut self) {
        let Some(d) = self.draft() else { return };
        let Some(&i) = self.selected.iter().next() else { return };
        let (r, col) = (i / proto::COLS, i % proto::COLS);
        if let Some(&c) = d.custom_colors.rows.get(r).and_then(|row| row.get(col)) {
            self.paint_color = c;
            self.paint_hsv = rgb_to_hsv(c);
        }
    }

    pub fn color_value(&self, target: ColorTarget) -> Rgb {
        match target {
            ColorTarget::Main => {
                if self.draft().is_some() {
                    hsv_to_rgb(self.main_hsv.0, self.main_hsv.1, self.main_hsv.2)
                } else {
                    Rgb::BLACK
                }
            }
            ColorTarget::Paint => self.paint_color,
        }
    }

    pub fn color_hsv(&self, target: ColorTarget) -> (f32, f32, f32) {
        match target {
            ColorTarget::Main => self.main_hsv,
            ColorTarget::Paint => self.paint_hsv,
        }
    }

    pub fn start_color_drag(&mut self, target: ColorTarget, part: ColorPart, pos: gpui::Point<Pixels>) {
        if self.light_locked || self.draft().is_none() {
            return;
        }
        self.editing = None;
        self.hex_editing = None;
        self.rgb_editing = None;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.accent_hex_editing = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        self.remap_search_active = false;
        self.adv_key_search_active = false;
        self.macro_delay_edit = None;
        self.drafts.begin_group();
        self.color_drag = Some(ColorDrag { target, part });
        self.color_from_mouse(pos);
    }

    pub fn color_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some(drag) = &self.color_drag else { return };
        let (target, part) = (drag.target, drag.part);
        let Some(b) = self.color_bounds.borrow().get(&(target, part)).copied() else { return };
        let fx = (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
        let fy = (f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0)).clamp(0.0, 1.0);
        let (mut h, mut s, mut v) = self.color_hsv(target);
        match part {
            ColorPart::Sv => {
                s = fx;
                v = 1.0 - fy;
            }
            ColorPart::Hue => {
                h = fx * 359.5;
                if s < 0.01 && v < 0.01 {
                    s = 1.0;
                    v = 1.0;
                }
            }
        }
        let rgb = hsv_to_rgb(h, s, v);
        match target {
            ColorTarget::Main => {
                self.main_hsv = (h, s, v);
                self.drafts.edit(|d| d.light.color = rgb);
            }
            ColorTarget::Paint => {
                self.paint_hsv = (h, s, v);
                self.paint_color = rgb;
                if !self.selected.is_empty() {
                    self.paint_selected(rgb);
                }
            }
        }
    }

    pub fn start_hex_editing(&mut self, target: ColorTarget) {
        if self.light_locked || self.draft().is_none() {
            return;
        }
        self.editing = None;
        self.rgb_editing = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        let hex = self.color_value(target).to_string();
        self.hex_editing = Some((target, hex));
    }

    fn commit_hex_editing(&mut self) {
        if let Some((target, text)) = self.hex_editing.take()
            && let Ok(c) = text.parse::<Rgb>()
        {
            match target {
                ColorTarget::Main => self.set_light_color(c),
                ColorTarget::Paint => self.set_paint_color(c, true),
            }
        }
    }

    pub fn start_rgb_editing(&mut self, target: ColorTarget, chan: u8) {
        if self.light_locked || self.draft().is_none() {
            return;
        }
        self.editing = None;
        self.hex_editing = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        let c = self.color_value(target);
        let cur = match chan {
            0 => c.r,
            1 => c.g,
            _ => c.b,
        };
        self.rgb_editing = Some((target, chan, cur.to_string()));
    }

    fn commit_rgb_editing(&mut self) {
        if let Some((target, chan, text)) = self.rgb_editing.take()
            && let Ok(val) = text.trim().parse::<u16>()
        {
            let v = val.min(255) as u8;
            let mut c = self.color_value(target);
            match chan {
                0 => c.r = v,
                1 => c.g = v,
                _ => c.b = v,
            }
            match target {
                ColorTarget::Main => self.set_light_color(c),
                ColorTarget::Paint => self.set_paint_color(c, true),
            }
        }
    }

    // ------------------------------------------------------------ remap & macros

    pub fn assign_keycode(&mut self, code: u16) {
        if self.selected.is_empty() || self.draft().is_none() {
            return;
        }
        let layer = self.active_layer;
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| draft::set_keymap_codes(d, layer, &keys, code));
    }

    pub fn reset_selected_keys(&mut self) {
        if self.selected.is_empty() || self.draft().is_none() {
            return;
        }
        let layer = self.active_layer;
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| draft::reset_keymap_keys(d, layer, &keys));
    }

    pub fn apply_preset(&mut self, preset: RemapPreset) {
        if self.draft().is_none() {
            return;
        }
        let layer = self.active_layer;
        self.drafts.edit(|d| draft::apply_remap_preset(d, layer, preset));
    }

    pub fn macro_add_key(&mut self, key: u8, cx: &mut Context<Self>) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        let delay = MACRO_DELAY_DEFAULT_MS;
        match self.macro_add_mode {
            remap::MacroAddMode::Tap => {
                acts.push(MacroAction::Down(key));
                acts.push(MacroAction::Delay(delay));
                acts.push(MacroAction::Up(key));
                acts.push(MacroAction::Delay(delay));
            }
            remap::MacroAddMode::Down => {
                acts.push(MacroAction::Down(key));
                acts.push(MacroAction::Delay(delay));
            }
            remap::MacroAddMode::Up => {
                acts.push(MacroAction::Up(key));
                acts.push(MacroAction::Delay(delay));
            }
        }
        self.save_macro_slot(slot, acts, cx);
    }

    pub fn macro_add_delay(&mut self, ms: u16, cx: &mut Context<Self>) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        acts.push(MacroAction::Delay(ms.clamp(MACRO_DELAY_MIN_MS, MACRO_DELAY_MAX_MS)));
        self.save_macro_slot(slot, acts, cx);
    }

    pub fn macro_clear_slot(&mut self, slot: usize) {
        self.macro_delay_edit = None;
        self.drafts.edit(|d| {
            let _ = draft::set_macro_actions(d, slot, Vec::new());
        });
    }

    pub fn macro_move_step(&mut self, from: usize, to: usize) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        if from < acts.len() && to < acts.len() {
            acts.swap(from, to);
            self.macro_delay_edit = None;
            self.drafts.edit(|p| {
                let _ = draft::set_macro_actions(p, slot, acts);
            });
        }
    }

    pub fn macro_delete_step(&mut self, idx: usize) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        if idx < acts.len() {
            acts.remove(idx);
            self.macro_delay_edit = None;
            self.drafts.edit(|p| {
                let _ = draft::set_macro_actions(p, slot, acts);
            });
        }
    }

    pub fn start_macro_delay_edit(&mut self, idx: usize) {
        let ms = self
            .draft()
            .and_then(|d| d.macros.macros.get(self.active_macro))
            .and_then(|v| v.get(idx))
            .and_then(|a| match *a {
                MacroAction::Delay(ms) => Some(ms),
                _ => None,
            });
        if let Some(ms) = ms {
            self.remap_search_active = false;
            self.editing = None;
            self.macro_delay_edit = Some((idx, ms.to_string()));
        }
    }

    fn commit_macro_delay_edit(&mut self, cx: &mut Context<Self>) {
        if let Some((idx, text)) = self.macro_delay_edit.take()
            && let Ok(ms_raw) = text.trim().parse::<u32>()
            && let Some(d) = self.draft()
        {
            let ms = ms_raw.clamp(MACRO_DELAY_MIN_MS as u32, MACRO_DELAY_MAX_MS as u32) as u16;
            let slot = self.active_macro;
            let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
            if let Some(a @ MacroAction::Delay(_)) = acts.get_mut(idx) {
                *a = MacroAction::Delay(ms);
                self.save_macro_slot(slot, acts, cx);
            }
        }
    }

    fn save_macro_slot(&mut self, slot: usize, acts: Vec<MacroAction>, cx: &mut Context<Self>) {
        let mut err_msg: Option<String> = None;
        self.drafts.edit(|p| {
            if let Err(e) = draft::set_macro_actions(p, slot, acts) {
                err_msg = Some(format!("{e:#}"));
            }
        });
        if let Some(msg) = err_msg {
            self.toast(true, "Macro buffer full", vec![msg], cx);
        }
    }

    // ------------------------------------------------------------ advanced keys

    pub fn open_new_adv_editor(&mut self, kind: u8) {
        let mut sel_iter = self.selected.iter().copied();
        let pos1 = sel_iter.next().map(|i| ((i / COLS) as u8, (i % COLS) as u8));
        let pos2 = sel_iter.next().map(|i| ((i / COLS) as u8, (i % COLS) as u8));
        let travel = self
            .draft()
            .and_then(|d| self.selected.iter().next().map(|&i| d.actuation[i]))
            .unwrap_or(1.60)
            .clamp(madctl::features::advanced::PAIR_TRAVEL_MIN_MM, madctl::features::advanced::PAIR_TRAVEL_MAX_MM);
        let travel = (travel * 50.0).round() / 50.0;
        let layer = self.active_layer;
        self.adv_key_search.clear();
        self.adv_key_search_active = false;
        self.adv_editor = Some(match kind {
            0 => {
                self.active_layer = Layer::WinBase;
                advanced::AdvEditor::Pair {
                    slot: None,
                    is_socd: false,
                    mode: PairMode::RappySnappy,
                    key1: pos1,
                    key2: pos2,
                    travel_mm: travel,
                    rapid_trigger: false,
                    picking_key: if pos1.is_some() && pos2.is_none() { 1 } else { 0 },
                }
            }
            1 => {
                self.active_layer = Layer::WinBase;
                advanced::AdvEditor::Pair {
                    slot: None,
                    is_socd: true,
                    mode: PairMode::SocdLastInput,
                    key1: pos1,
                    key2: pos2,
                    travel_mm: travel,
                    rapid_trigger: true,
                    picking_key: if pos1.is_some() && pos2.is_none() { 1 } else { 0 },
                }
            }
            2 => advanced::AdvEditor::Dks {
                layer,
                target: pos1,
                rows: [(0, [DksEvent::None; 4]); 4],
                picking_row: None,
                picking_trigger: pos1.is_none(),
            },
            3 => advanced::AdvEditor::ModTap {
                layer,
                target: pos1,
                tap: 0x0029,  // Esc
                hold: 0x00E0, // L-Ctrl
                hold_ms: 200,
                picking_action: None,
                picking_trigger: pos1.is_none(),
            },
            _ => advanced::AdvEditor::Toggle {
                layer,
                target: pos1,
                key: 0x00E1, // L-Shift
                picking_action: false,
                picking_trigger: pos1.is_none(),
            },
        });
    }

    pub fn commit_adv_editor(&mut self, cx: &mut Context<Self>) {
        advanced::commit_editor(self, cx);
    }

    // ------------------------------------------------------------ selection

    pub fn key_down(&mut self, i: usize) {
        self.editing = None;
        self.hex_editing = None;
        self.rgb_editing = None;
        self.accent_hex_editing = None;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.libhmk_socd_swap = false;
        if self.conn.usb_mode != UsbMode::CustomLibhmk
            && self.page == Page::Advanced
            && let Some(ed) = &mut self.adv_editor
            && ed.accepts_keyboard_click()
        {
            ed.on_keyboard_click((i / COLS) as u8, (i % COLS) as u8);
            self.drag = None;
            return;
        }
        if self.page == Page::Remap {
            // Single-click focuses one key cleanly for remapping; dragging still paints multiple keys.
            if self.selected.len() == 1 && self.selected.contains(&i) {
                self.selected.clear();
                self.drag = Some(false);
            } else {
                self.selected.clear();
                self.selected.insert(i);
                self.drag = Some(true);
            }
            return;
        }
        let add = !self.selected.contains(&i);
        self.drag = Some(add);
        if add {
            self.selected.insert(i);
        } else {
            self.selected.remove(&i);
        }
    }

    pub fn key_drag(&mut self, i: usize, e: &MouseMoveEvent) -> bool {
        if e.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return false;
        }
        match self.drag {
            Some(true) => self.selected.insert(i),
            Some(false) => self.selected.remove(&i),
            None => false,
        }
    }

    pub fn select_all(&mut self) {
        self.selected = all_keys();
        self.libhmk_socd_swap = false;
    }

    pub fn select_key_group(&mut self, g: KeyGroup) {
        self.selected.clear();
        for k in LAYOUT {
            let matches = match g {
                KeyGroup::Wasd => matches!(k.label, "W" | "A" | "S" | "D"),
                KeyGroup::Alphas => {
                    k.label.len() == 1 && k.label.as_bytes()[0].is_ascii_alphabetic()
                }
                KeyGroup::Modifiers => matches!(
                    k.label,
                    "Left Shift"
                        | "Right Shift"
                        | "Left Ctrl"
                        | "Right Ctrl"
                        | "Left Alt"
                        | "Right Alt"
                        | "Left Win"
                        | "Caps Lock"
                        | "Tab"
                        | "Enter"
                        | "Backspace"
                        | "Space"
                        | "Menu"
                        | "Fn"
                ),
            };
            if matches {
                self.selected.insert(proto::key_index(k.row as usize, k.col as usize));
            }
        }
        self.libhmk_socd_swap = false;
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.split_ui = false;
        self.libhmk_rt_split = false;
        self.libhmk_socd_swap = false;
    }

    // ------------------------------------------------------------ sliders

    pub fn slider_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some(s) = &self.slider else { return };
        let (f, vertical) = (s.field, s.vertical);
        let Some(b) = self.slider_bounds.borrow().get(&f).copied() else { return };
        let frac = if vertical {
            (f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0)).clamp(0.0, 1.0)
        } else {
            (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0)
        };
        let (lo, hi, _) = self.range(f);
        self.set_field(f, lo + frac * (hi - lo));
    }

    pub fn start_slider(&mut self, f: Field, vertical: bool, pos: gpui::Point<Pixels>) {
        if !self.field_enabled(f) {
            return;
        }
        self.editing = None;
        self.hex_editing = None;
        self.rgb_editing = None;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        self.accent_hex_editing = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        self.remap_search_active = false;
        self.adv_key_search_active = false;
        self.macro_delay_edit = None;
        self.drafts.begin_group();
        self.slider = Some(SliderDrag { field: f, vertical });
        self.slider_from_mouse(pos);
    }

    fn end_drags(&mut self, cx: &mut Context<Self>) -> bool {
        let ended_drag = self.drag.take().is_some();
        let ended_slider = self.slider.take().is_some();
        let ended_color = self.color_drag.take().is_some();
        if ended_slider || ended_color {
            self.drafts.end_group();
        }
        let ended_hmk_slider = self.libhmk_slider.take().is_some();
        let ended_hmk_color = self.libhmk_color_drag.take().is_some();
        if (ended_hmk_slider || ended_hmk_color)
            && let Some(base) = self.libhmk_drag_base.take()
            && let Some(now) = self.libhmk.as_ref()
            && !now.settings_eq(&base)
        {
            self.push_libhmk_undo(base);
            cx.notify();
        } else if ended_hmk_slider || ended_hmk_color {
            self.libhmk_drag_base = None;
        }
        let ended_hmk_dnd = self.libhmk_clear_drag();
        ended_drag || ended_slider || ended_color || ended_hmk_slider || ended_hmk_color || ended_hmk_dnd
    }

    // ------------------------------------------------------------ number boxes

    pub fn start_editing(&mut self, f: Field) {
        if self.field_enabled(f) {
            self.hex_editing = None;
            self.rgb_editing = None;
            self.light_menu = None;
        self.libhmk_preset_menu_open = false;
            self.remap_search_active = false;
            self.adv_key_search_active = false;
            self.macro_delay_edit = None;
            let text = self
                .value(f)
                .get()
                .map(|v| if f.is_percent() { format!("{v:.0}") } else { format!("{v:.2}") })
                .unwrap_or_default();
            self.editing = Some((f, text));
        }
    }

    fn commit_editing(&mut self) {
        if let Some((f, text)) = self.editing.take()
            && let Ok(v) = text.replace(',', ".").trim().parse::<f32>()
        {
            self.set_field(f, v);
        }
    }

    // ------------------------------------------------------------ keys

    fn typed_char(k: &gpui::Keystroke) -> Option<char> {
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return None;
        }
        if let Some(ch) = k.key_char.as_deref().and_then(|s| s.chars().next()).filter(|c| !c.is_control()) {
            return Some(ch);
        }
        if k.key.len() == 1 && !k.modifiers.shift {
            return k.key.chars().next().filter(|c| !c.is_control());
        }
        None
    }

    fn sanitize_hex_paste(clip: &str) -> String {
        let trimmed = clip.trim();
        let has_hash = trimmed.starts_with('#');
        let digits: String = trimmed.chars().filter(|c| c.is_ascii_hexdigit()).take(6).collect();
        if digits.is_empty() {
            String::new()
        } else if has_hash {
            format!("#{digits}")
        } else {
            digits
        }
    }

    fn commit_accent_hex_editing(&mut self) {
        if let Some(raw) = self.accent_hex_editing.take() {
            let clean = raw.trim().trim_start_matches('#');
            if clean.len() == 6
                && let Ok(val) = u32::from_str_radix(clean, 16)
            {
                theme::set_accent(val);
            }
        }
    }

    fn sanitize_decimal_paste(clip: &str, is_int: bool, max_len: usize) -> String {
        let mut out = String::new();
        let mut has_dot = false;
        for c in clip.trim().chars() {
            if out.len() >= max_len {
                break;
            }
            if c.is_ascii_digit() {
                out.push(c);
            } else if !is_int && (c == '.' || c == ',') && !has_dot {
                out.push('.');
                has_dot = true;
            }
        }
        out
    }

    fn edit_search_key(
        buf: &mut String,
        active: &mut bool,
        max_len: usize,
        k: &gpui::Keystroke,
        cx: &mut Context<Self>,
    ) {
        let ctrl = k.modifiers.control;
        let alt = k.modifiers.alt;
        let plat = k.modifiers.platform;
        match k.key.as_str() {
            "escape" => {
                if buf.is_empty() {
                    *active = false;
                } else {
                    buf.clear();
                }
            }
            "enter" => *active = false,
            "a" if ctrl => buf.clear(),
            "backspace" if ctrl => buf.clear(),
            "backspace" => {
                buf.pop();
            }
            "v" if ctrl => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(clip) = item.text()
                {
                    for c in clip.chars() {
                        if buf.chars().count() >= max_len {
                            break;
                        }
                        if !c.is_control() {
                            buf.push(c);
                        }
                    }
                }
            }
            "space" if !ctrl && !alt && !plat => {
                if buf.chars().count() < max_len {
                    buf.push(' ');
                }
            }
            _ if !ctrl && !alt && !plat => {
                if let Some(ch) = k.key_char.as_deref().and_then(|s| s.chars().next()).filter(|c| !c.is_control()) {
                    if buf.chars().count() < max_len {
                        buf.push(ch);
                    }
                } else if k.key.len() == 1 {
                    let c = k.key.chars().next().unwrap();
                    if !c.is_control() && buf.chars().count() < max_len {
                        buf.push(if k.modifiers.shift { c.to_ascii_uppercase() } else { c });
                    }
                }
            }
            _ => {}
        }
    }

    /// Returns `Some(true)` on Enter (commit), `Some(false)` on Escape (cancel), `None` on edit.
    fn edit_digits_key(
        text: &mut String,
        max_len: usize,
        k: &gpui::Keystroke,
        ch: Option<char>,
        cx: &mut Context<Self>,
    ) -> Option<bool> {
        let ctrl = k.modifiers.control;
        match k.key.as_str() {
            "enter" => Some(true),
            "escape" => Some(false),
            "a" if ctrl => {
                text.clear();
                None
            }
            "backspace" if ctrl => {
                text.clear();
                None
            }
            "backspace" => {
                text.pop();
                None
            }
            "v" if ctrl => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(clip) = item.text()
                {
                    let cleaned: String = clip.chars().filter(|c| c.is_ascii_digit()).take(max_len).collect();
                    if !cleaned.is_empty() {
                        *text = cleaned;
                    }
                }
                None
            }
            _ => {
                if let Some(c) = ch
                    && c.is_ascii_digit()
                    && text.len() < max_len
                {
                    text.push(c);
                }
                None
            }
        }
    }

    /// Returns `Some(true)` on Enter (commit), `Some(false)` on Escape (cancel), `None` on edit.
    fn edit_decimal_key(
        text: &mut String,
        is_int: bool,
        max_len: usize,
        k: &gpui::Keystroke,
        ch: Option<char>,
        cx: &mut Context<Self>,
    ) -> Option<bool> {
        let ctrl = k.modifiers.control;
        match k.key.as_str() {
            "enter" => Some(true),
            "escape" => Some(false),
            "a" if ctrl => {
                text.clear();
                None
            }
            "backspace" if ctrl => {
                text.clear();
                None
            }
            "backspace" => {
                text.pop();
                None
            }
            "v" if ctrl => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(clip) = item.text()
                {
                    let cleaned = Self::sanitize_decimal_paste(&clip, is_int, max_len);
                    if !cleaned.is_empty() {
                        *text = cleaned;
                    }
                }
                None
            }
            _ => {
                if let Some(c) = ch
                    && text.len() < max_len
                    && (c.is_ascii_digit()
                        || (!is_int && (c == '.' || c == ',') && !text.contains('.') && !text.contains(',')))
                {
                    text.push(c);
                }
                None
            }
        }
    }

    /// Returns `Some(true)` on Enter (commit), `Some(false)` on Escape (cancel), `None` on edit.
    fn edit_hex_key(text: &mut String, k: &gpui::Keystroke, ch: Option<char>, cx: &mut Context<Self>) -> Option<bool> {
        let ctrl = k.modifiers.control;
        match k.key.as_str() {
            "enter" => Some(true),
            "escape" => Some(false),
            "a" if ctrl => {
                text.clear();
                None
            }
            "backspace" if ctrl => {
                text.clear();
                None
            }
            "backspace" => {
                text.pop();
                None
            }
            "v" if ctrl => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(clip) = item.text()
                {
                    let cleaned = Self::sanitize_hex_paste(&clip);
                    if !cleaned.is_empty() {
                        *text = cleaned;
                    }
                }
                None
            }
            _ => {
                if let Some(c) = ch
                    && (c.is_ascii_hexdigit() || (c == '#' && text.is_empty()))
                    && text.len() < 7
                {
                    text.push(c);
                }
                None
            }
        }
    }

    fn nav_pages_for_rail(rail: usize) -> &'static [Page] {
        match rail {
            0 => &[Page::Quick, Page::Actuation, Page::Rapid, Page::Lighting, Page::Remap, Page::Advanced],
            1 => &[Page::General, Page::Switch, Page::Backups],
            _ => &[Page::Help],
        }
    }

    fn focus_stops(&self) -> Vec<FocusArea> {
        let mut stops = vec![FocusArea::Rail(0), FocusArea::Rail(1), FocusArea::Rail(2)];
        let nav_len = Self::nav_pages_for_rail(self.page.rail()).len();
        for i in 0..nav_len {
            stops.push(FocusArea::Sidebar(i));
        }
        if self.page.has_keyboard() {
            stops.push(FocusArea::Keyboard);
        }
        stops.push(FocusArea::PrimaryAction);
        stops
    }

    fn cycle_focus(&mut self, reverse: bool) {
        let stops = self.focus_stops();
        if stops.is_empty() {
            return;
        }
        let next = match self.focus_area.and_then(|cur| stops.iter().position(|&s| s == cur)) {
            Some(pos) => {
                if reverse {
                    stops[(pos + stops.len() - 1) % stops.len()]
                } else {
                    stops[(pos + 1) % stops.len()]
                }
            }
            None => {
                if reverse {
                    *stops.last().unwrap()
                } else {
                    stops[0]
                }
            }
        };
        self.focus_area = Some(next);
        if next == FocusArea::Keyboard {
            self.kb_focus_key = self
                .selected
                .iter()
                .next()
                .copied()
                .or_else(|| LAYOUT.first().map(|k| proto::key_index(k.row as usize, k.col as usize)));
        }
    }

    /// Move `self.kb_focus_key` spatially across the 60% `LAYOUT` using visual row & x-center.
    fn move_kb_focus(&mut self, dir: &str) {
        let mut row_x = [0.0f32; 5];
        let mut geom: Vec<(usize, u8, f32)> = Vec::with_capacity(LAYOUT.len());
        for k in LAYOUT {
            let r = (k.row as usize).min(4);
            let cx_u = row_x[r] + k.width * 0.5;
            row_x[r] += k.width;
            geom.push((proto::key_index(k.row as usize, k.col as usize), k.row, cx_u));
        }
        if geom.is_empty() {
            return;
        }
        let cur_idx = self
            .kb_focus_key
            .and_then(|cur| geom.iter().position(|&(m, _, _)| m == cur))
            .unwrap_or(0);
        let (_, cur_row, cur_x) = geom[cur_idx];
        let next_m = match dir {
            "left" | "right" => {
                let row_keys: Vec<usize> = geom.iter().filter(|&&(_, r, _)| r == cur_row).map(|&(m, _, _)| m).collect();
                let pos = row_keys.iter().position(|&m| m == geom[cur_idx].0).unwrap_or(0);
                if dir == "left" {
                    row_keys[pos.saturating_sub(1)]
                } else {
                    row_keys[(pos + 1).min(row_keys.len() - 1)]
                }
            }
            "up" | "down" => {
                let target_row = if dir == "up" {
                    cur_row.saturating_sub(1)
                } else {
                    (cur_row + 1).min(4)
                };
                if target_row == cur_row {
                    geom[cur_idx].0
                } else {
                    geom.iter()
                        .filter(|&&(_, r, _)| r == target_row)
                        .min_by(|a, b| (a.2 - cur_x).abs().total_cmp(&(b.2 - cur_x).abs()))
                        .map(|&(m, _, _)| m)
                        .unwrap_or(geom[cur_idx].0)
                }
            }
            _ => geom[cur_idx].0,
        };
        self.kb_focus_key = Some(next_m);
    }

    fn on_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let ctrl = k.modifiers.control;
        let alt = k.modifiers.alt;
        let shift = k.modifiers.shift;
        let ch = Self::typed_char(k);
        if let Some((_, text)) = &mut self.macro_delay_edit {
            match Self::edit_digits_key(text, 5, k, ch, cx) {
                Some(true) => self.commit_macro_delay_edit(cx),
                Some(false) => self.macro_delay_edit = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if self.remap_search_active {
            Self::edit_search_key(&mut self.remap_search, &mut self.remap_search_active, 40, k, cx);
            cx.notify();
            return;
        }
        if self.libhmk_remap_search_active {
            Self::edit_search_key(&mut self.libhmk_remap_search, &mut self.libhmk_remap_search_active, 40, k, cx);
            cx.notify();
            return;
        }
        if let Some((_, text)) = &mut self.profile_editing {
            match k.key.as_str() {
                "enter" => self.commit_profile_rename(),
                "escape" => self.profile_editing = None,
                "a" if ctrl => text.clear(),
                "backspace" if ctrl => text.clear(),
                "backspace" => {
                    text.pop();
                }
                "v" if ctrl => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(clip) = item.text()
                    {
                        for c in clip.chars() {
                            if text.chars().count() >= 24 {
                                break;
                            }
                            if !c.is_control() {
                                text.push(c);
                            }
                        }
                    }
                }
                "space" if !ctrl && !alt && !k.modifiers.platform => {
                    if text.chars().count() < 24 {
                        text.push(' ');
                    }
                }
                _ if !ctrl && !alt && !k.modifiers.platform => {
                    if let Some(c) = ch
                        && text.chars().count() < 24
                    {
                        text.push(c);
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        if self.adv_key_search_active {
            Self::edit_search_key(&mut self.adv_key_search, &mut self.adv_key_search_active, 32, k, cx);
            cx.notify();
            return;
        }
        if let Some((_, _, text)) = &mut self.rgb_editing {
            match Self::edit_digits_key(text, 3, k, ch, cx) {
                Some(true) => self.commit_rgb_editing(),
                Some(false) => self.rgb_editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if let Some((_, text)) = &mut self.hex_editing {
            match Self::edit_hex_key(text, k, ch, cx) {
                Some(true) => self.commit_hex_editing(),
                Some(false) => self.hex_editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if let Some(text) = &mut self.accent_hex_editing {
            match Self::edit_hex_key(text, k, ch, cx) {
                Some(true) => self.commit_accent_hex_editing(),
                Some(false) => self.accent_hex_editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if let Some((_, text)) = &mut self.libhmk_rgb_editing {
            match Self::edit_digits_key(text, 3, k, ch, cx) {
                Some(true) => self.commit_libhmk_rgb_editing(cx),
                Some(false) => self.libhmk_rgb_editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if let Some(text) = &mut self.libhmk_hex_editing {
            match Self::edit_hex_key(text, k, ch, cx) {
                Some(true) => self.commit_libhmk_hex_editing(cx),
                Some(false) => self.libhmk_hex_editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if let Some((f, text)) = &mut self.libhmk_num_editing {
            let is_int = f.is_int();
            match Self::edit_decimal_key(text, is_int, 5, k, ch, cx) {
                Some(true) => self.commit_libhmk_num_editing(cx),
                Some(false) => self.libhmk_num_editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        if let Some((f, text)) = &mut self.editing {
            let is_int = f.is_percent();
            match Self::edit_decimal_key(text, is_int, 5, k, ch, cx) {
                Some(true) => self.commit_editing(),
                Some(false) => self.editing = None,
                None => {}
            }
            cx.notify();
            return;
        }
        let modal_open = self.dialog.is_some();
        let key = k.key.as_str();
        // Alt+1..Alt+6 jump to the 6 Keyboard pages.
        if alt && !ctrl && !shift && !modal_open && !self.calibrating() {
            let target = match key {
                "1" => Some(Page::Quick),
                "2" => Some(Page::Actuation),
                "3" => Some(Page::Rapid),
                "4" => Some(Page::Lighting),
                "5" => Some(Page::Remap),
                "6" => Some(Page::Advanced),
                _ => None,
            };
            if let Some(p) = target {
                self.set_page(p);
                cx.notify();
                return;
            }
        }
        // Tab / Shift+Tab keyboard focus cycling.
        if !ctrl && !alt && key == "tab" && !modal_open && !self.calibrating() {
            self.cycle_focus(shift);
            cx.notify();
            return;
        }
        // Focused-area keyboard actions (Rail, Sidebar, Keyboard, PrimaryAction).
        if !ctrl && !alt && !modal_open && !self.calibrating()
            && let Some(area) = self.focus_area
        {
            match area {
                FocusArea::Rail(i) => match key {
                    "enter" | "space" => {
                        let p = match i {
                            0 => Page::Quick,
                            1 => Page::General,
                            _ => Page::Help,
                        };
                        self.set_page(p);
                        cx.notify();
                        return;
                    }
                    "up" => {
                        self.focus_area = Some(FocusArea::Rail((i + 2) % 3));
                        cx.notify();
                        return;
                    }
                    "down" => {
                        self.focus_area = Some(FocusArea::Rail((i + 1) % 3));
                        cx.notify();
                        return;
                    }
                    _ => {}
                },
                FocusArea::Sidebar(i) => {
                    let pages = Self::nav_pages_for_rail(self.page.rail());
                    if !pages.is_empty() {
                        let cur = i.min(pages.len() - 1);
                        match key {
                            "up" => {
                                self.focus_area = Some(FocusArea::Sidebar((cur + pages.len() - 1) % pages.len()));
                                cx.notify();
                                return;
                            }
                            "down" => {
                                self.focus_area = Some(FocusArea::Sidebar((cur + 1) % pages.len()));
                                cx.notify();
                                return;
                            }
                            "enter" | "space" => {
                                self.set_page(pages[cur]);
                                cx.notify();
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                FocusArea::Keyboard if self.page.has_keyboard() => match key {
                    "left" | "right" | "up" | "down" => {
                        self.move_kb_focus(key);
                        cx.notify();
                        return;
                    }
                    "space" | "enter" => {
                        if let Some(idx) = self.kb_focus_key {
                            if self.conn.usb_mode != UsbMode::CustomLibhmk
                                && self.page == Page::Advanced
                                && let Some(ed) = &mut self.adv_editor
                                && ed.accepts_keyboard_click()
                            {
                                ed.on_keyboard_click((idx / COLS) as u8, (idx % COLS) as u8);
                            } else if self.selected.contains(&idx) {
                                self.selected.remove(&idx);
                            } else {
                                self.selected.insert(idx);
                            }
                            self.libhmk_socd_swap = false;
                            cx.notify();
                            return;
                        }
                    }
                    _ => {}
                },
                FocusArea::PrimaryAction => {
                    if matches!(key, "enter" | "space") {
                        if self.conn.usb_mode == UsbMode::CustomLibhmk {
                            if self.libhmk_is_dirty() && !self.busy() {
                                self.open_dialog(Dialog::CustomReview);
                            }
                        } else if self.drafts.is_dirty() && self.can_write() && !self.busy() {
                            self.open_dialog(Dialog::Review);
                        }
                        cx.notify();
                        return;
                    }
                }
                _ => {}
            }
        }
        // Keyboard value stepping ([ / ] or - / =) on Quick / Actuation / Rapid when keys are selected.
        if !ctrl && !alt && !modal_open && !self.calibrating() && !self.selected.is_empty()
            && matches!(self.page, Page::Quick | Page::Actuation | Page::Rapid)
        {
            let step_dir = match (key, ch) {
                ("[" | "-", _) | (_, Some('[' | '-')) => Some(-1.0f32),
                ("]" | "=", _) | (_, Some(']' | '=')) => Some(1.0f32),
                _ => None,
            };
            if let Some(dir) = step_dir {
                if self.conn.usb_mode == UsbMode::CustomLibhmk {
                    let f = if matches!(self.page, Page::Quick | Page::Actuation) {
                        LibhmkField::Actuation
                    } else {
                        LibhmkField::RtDown
                    };
                    self.libhmk_step_field(f, dir, cx);
                } else {
                    let f = if matches!(self.page, Page::Quick | Page::Actuation) {
                        Field::Actuation
                    } else {
                        Field::RtPress
                    };
                    self.step_field(f, dir);
                }
                cx.notify();
                return;
            }
        }
        match (ctrl, shift, key) {
            (true, false, "z") if !modal_open && !self.calibrating() => {
                if self.conn.usb_mode == UsbMode::CustomLibhmk {
                    self.libhmk_undo();
                } else {
                    self.undo();
                }
            }
            (true, _, "y") | (true, true, "z") if !modal_open && !self.calibrating() => {
                if self.conn.usb_mode == UsbMode::CustomLibhmk {
                    self.libhmk_redo();
                } else {
                    self.redo();
                }
            }
            (true, false, "s")
                if !modal_open && !self.calibrating() && self.conn.usb_mode == UsbMode::CustomLibhmk =>
            {
                self.libhmk_save(cx);
            }
            (true, false, "a") if !modal_open && !self.calibrating() && self.page.has_keyboard() => self.select_all(),
            (false, _, "escape") => {
                self.compact_tooltip = None;
                if self.light_menu.is_some() || self.libhmk_preset_menu_open || self.profile_menu_open {
                    self.light_menu = None;
                    self.libhmk_preset_menu_open = false;
                    self.profile_menu_open = false;
                } else if self.help_pinned.is_some() {
                    self.help_pinned = None;
                } else if self.sidebar_overlay {
                    self.sidebar_overlay = false;
                } else if self.dialog.is_some() {
                    self.dialog = None;
                    self.fw_confirm = None;
                } else if self.libhmk_adv_editing {
                    self.libhmk_adv_editing = false;
                    self.libhmk_adv_edit_slot = None;
                } else if self.adv_editor.is_some() {
                    self.adv_editor = None;
                    self.adv_key_search.clear();
                    self.adv_key_search_active = false;
                } else if self.profile_icon_picker_open {
                    self.profile_icon_picker_open = false;
                } else if self.backup_confirm.is_some() {
                    self.backup_confirm = None;
                } else if self.libhmk_confirm_action.is_some() {
                    self.libhmk_confirm_action = None;
                } else if self.libhmk_clear_drag() {
                    // Drag cancelled
                } else if !self.selected.is_empty() {
                    self.clear_selection();
                } else if self.focus_area.is_some() {
                    self.focus_area = None;
                } else {
                    self.clear_selection();
                }
            }
            _ => return,
        }
        cx.notify();
    }
}

impl Render for Leiifa {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = window.is_window_active();
        if active != self.win_active {
            self.win_active = active;
            self.sync_live();
        }
        let size = window.viewport_size();
        if fx::hover_animating() {
            window.request_animation_frame();
        }
        pages::root(self, cx, f32::from(size.width), f32::from(size.height))
            .track_focus(&self.focus)
            // a click anywhere outside a pinned "?" popover, dropdown, or active text box closes/commits it
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let a = this.help_pinned.take().is_some();
                    let b = this.light_menu.take().is_some();
                    let b2 = std::mem::take(&mut this.libhmk_preset_menu_open);
                    let c = std::mem::take(&mut this.remap_search_active);
                    let d = std::mem::take(&mut this.adv_key_search_active);
                    let e = this.macro_delay_edit.is_some();
                    if e {
                        this.commit_macro_delay_edit(cx);
                    }
                    let f1 = this.editing.is_some();
                    if f1 {
                        this.commit_editing();
                    }
                    let f2 = this.hex_editing.is_some();
                    if f2 {
                        this.commit_hex_editing();
                    }
                    let f3 = this.rgb_editing.is_some();
                    if f3 {
                        this.commit_rgb_editing();
                    }
                    let f4 = this.accent_hex_editing.is_some();
                    if f4 {
                        this.commit_accent_hex_editing();
                    }
                    let f5 = this.libhmk_num_editing.is_some();
                    if f5 {
                        this.commit_libhmk_num_editing(cx);
                    }
                    let f6 = this.libhmk_hex_editing.is_some();
                    if f6 {
                        this.commit_libhmk_hex_editing(cx);
                    }
                    let f7 = this.libhmk_rgb_editing.is_some();
                    if f7 {
                        this.commit_libhmk_rgb_editing(cx);
                    }
                    let f8 = this.libhmk_confirm_action.take().is_some();
                    let f9 = this.backup_confirm.take().is_some();
                    let f10 = std::mem::take(&mut this.libhmk_remap_search_active);
                    let f11 = this.profile_editing.is_some();
                    if f11 {
                        this.commit_profile_rename();
                    }
                    let f12 = std::mem::take(&mut this.profile_icon_picker_open);
                    let f13 = std::mem::take(&mut this.profile_menu_open);
                    let f14 = this.compact_tooltip.take().is_some();
                    let f15 = this.focus_area.take().is_some();
                    if a || b || b2 || c || d || e || f1 || f2 || f3 || f4 || f5 || f6 || f7 || f8 || f9 || f10 || f11 || f12 || f13 || f14 || f15 {
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.on_key(e, cx)))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.slider.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.slider_from_mouse(e.position);
                    } else {
                        this.end_drags(cx);
                    }
                    cx.notify();
                } else if this.color_drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.color_from_mouse(e.position);
                    } else {
                        this.end_drags(cx);
                    }
                    cx.notify();
                } else if this.libhmk_slider.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.libhmk_slider_from_mouse(e.position);
                    } else {
                        this.end_drags(cx);
                    }
                    cx.notify();
                } else if this.libhmk_color_drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.libhmk_color_from_mouse(e.position);
                    } else {
                        this.end_drags(cx);
                    }
                    cx.notify();
                } else if this.libhmk_drag_payload.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        if this.libhmk_update_drag(e.position) {
                            cx.notify();
                        }
                    } else if this.libhmk_clear_drag() {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.end_drags(cx) {
                        cx.notify();
                    }
                }),
            )
    }
}

#[cfg(windows)]
fn pick_firmware_bin_file() -> Option<PathBuf> {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

    let filter: Vec<u16> = "Firmware Images (*.bin)\0*.bin\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Select official MAD60 HE V2 Stock firmware (.bin)\0"
        .encode_utf16()
        .collect();
    let mut file_buf = vec![0u16; 1024];

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: std::ptr::null(),
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&file_buf[..len])))
}

#[cfg(not(windows))]
fn pick_firmware_bin_file() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
mod single_instance {
    use std::ffi::c_void;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct Guard(*mut c_void);

    impl Guard {
        /// Acquire the per-session named mutex. If another instance is already running,
        /// restore & focus its existing window and return `None`.
        pub fn acquire(mutex_name: &str, window_title: &str) -> Option<Self> {
            let wide_mutex = to_wide(mutex_name);
            unsafe {
                let handle = CreateMutexW(std::ptr::null(), 0, wide_mutex.as_ptr());
                if handle.is_null() {
                    // Fail open if mutex creation unexpectedly fails so the app can still start.
                    return Some(Self(std::ptr::null_mut()));
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(handle);
                    let wide_title = to_wide(window_title);
                    let hwnd = FindWindowW(std::ptr::null(), wide_title.as_ptr());
                    if !hwnd.is_null() {
                        let cmd = if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW };
                        ShowWindow(hwnd, cmd);
                        SetForegroundWindow(hwnd);
                    }
                    return None;
                }
                Some(Self(handle))
            }
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

fn main() {
    #[cfg(windows)]
    let _single_instance = match single_instance::Guard::acquire("Local\\Leiifa60-HE-SingleInstance", APP_NAME) {
        Some(guard) => guard,
        None => return,
    };

    theme::load_saved_accent();
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let page = arg("--page").as_deref().and_then(Page::from_arg).unwrap_or(Page::Quick);
    let preselect = arg("--select").unwrap_or_default();
    let white = arg("--look").as_deref() != Some("black");
    let preview_cal = args.iter().any(|a| a == "--preview-calibration");
    let init_layer = arg("--layer").and_then(|s| s.parse::<u8>().ok()).and_then(|i| Layer::from_index(i).ok());
    let init_macros = args.iter().any(|a| a == "--macros");
    let init_subtab = arg("--subtab").and_then(|s| s.parse::<u8>().ok());
    let init_adv = arg("--adv-editor").as_deref().and_then(|s| match s {
        "rs" => Some(0),
        "socd" => Some(1),
        "dks" => Some(2),
        "mt" => Some(3),
        "tgl" => Some(4),
        _ => None,
    });

    Application::new().with_assets(assets::Assets).run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1600.), px(1000.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some(SharedString::from(APP_NAME)), ..Default::default() }),
                window_min_size: Some(size(px(720.), px(480.))),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| {
                    let mut app = Leiifa::new(
                        cx,
                        LaunchOpts {
                            page,
                            preselect: preselect.clone(),
                            white,
                            preview_cal,
                            init_layer,
                            init_macros,
                            init_adv,
                        },
                    );
                    if let Some(st) = init_subtab {
                        app.libhmk_remap_subtab = st.min(2);
                        app.sync_live();
                    }
                    app
                });
                window.focus(&view.read(cx).focus);
                view
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
