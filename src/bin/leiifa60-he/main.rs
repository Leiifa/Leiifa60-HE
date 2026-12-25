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
#![windows_subsystem = "windows"]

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
use madctl::features::keymap::{
    self, LAYOUT, Layer, MACRO_DELAY_DEFAULT_MS, MACRO_DELAY_MAX_MS, MACRO_DELAY_MIN_MS, MacroAction,
};
use madctl::features::lighting::{self, Effect, Rgb};
use madctl::features::performance::{self as perf, TravelLimits};
use madctl::iap::{self, FirmwareCandidate, FirmwareSlot, ParsedIap, ReleaseCheck, UsbMode};
use madctl::libhmk::{
    Actuation, ActuationHd, AdvancedKey, AdvancedKeyData, BoardHealth, GamepadOptions, LibhmkBackup, LibhmkDevice, LibhmkOptions,
    LibhmkStatus, MacroNode, NUM_ADVANCED_KEYS, NUM_KEYS, NUM_LAYERS, PerfConfig, RGB_LED_COUNT, RGB_MAX_LAYERS, RgbColor,
    RgbGlobalState, RgbIndicators, RgbLayer,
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
    Quick, Actuation, Rapid, Lighting, Remap, Advanced, General, Switch, Backups, Help,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Self::Quick => "Quick Settings",
            Self::Actuation => "Actuation Point",
            Self::Rapid => "Rapid Trigger",
            Self::Lighting => "Lighting",
            Self::Remap => "Remap",
            Self::Advanced => "Advanced Keys",
            Self::General => "General Settings",
            Self::Switch => "Switch Selector",
            Self::Backups => "Backups",
            Self::Help => "About",
        }
    }

    /// 0 = Keyboard, 1 = Settings, 2 = Help.
    pub fn rail(self) -> usize {
        match self {
            Self::Quick | Self::Actuation | Self::Rapid | Self::Lighting | Self::Remap | Self::Advanced => 0,
            Self::General | Self::Switch | Self::Backups => 1,
            Self::Help => 2,
        }
    }

    pub fn has_keyboard(self) -> bool {
        matches!(self, Self::Quick | Self::Actuation | Self::Rapid | Self::Lighting | Self::Remap | Self::Advanced | Self::Switch)
    }

    fn from_arg(s: &str) -> Option<Self> {
        Some(match s {
            "quick" => Self::Quick,
            "actuation" => Self::Actuation,
            "rapid" => Self::Rapid,
            "lighting" => Self::Lighting,
            "remap" => Self::Remap,
            "advanced" => Self::Advanced,
            "general" => Self::General,
            "switch" => Self::Switch,
            "backups" => Self::Backups,
            "help" | "about" => Self::Help,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Field {
    Actuation, RtPress, RtRelease, DzTop, DzBottom, LightBrightness, LightSpeed,
}

impl Field {
    pub fn is_percent(self) -> bool {
        matches!(self, Self::LightBrightness | Self::LightSpeed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorTarget { Main, Paint }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorPart { Sv, Hue }

/// Interactive slider / number-box fields for Custom `libhmk` (`373B:1123`) ONLY.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LibhmkField {
    Actuation, RtDown, RtUp, RgbBrightness, LayerOpacity, LayerSpeed, LayerWidth, TapTerm, DksBottomOut,
}

impl LibhmkField {
    pub fn unit(self) -> &'static str {
        match self {
            Self::Actuation | Self::RtDown | Self::RtUp | Self::DksBottomOut => "mm",
            Self::RgbBrightness | Self::LayerOpacity | Self::LayerSpeed | Self::LayerWidth => "%",
            Self::TapTerm => "ms",
        }
    }

    pub fn is_int(self) -> bool {
        matches!(self, Self::RgbBrightness | Self::LayerOpacity | Self::LayerSpeed | Self::LayerWidth | Self::TapTerm)
    }

    fn is_editor(self) -> bool {
        matches!(self, Self::TapTerm | Self::DksBottomOut)
    }

    fn needs_selection(self) -> bool {
        matches!(self, Self::Actuation | Self::RtDown | Self::RtUp)
    }
}

/// Active mode in Custom `libhmk` Lighting Studio.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LibhmkStudioMode {
    Base,
    Effect(usize),
    Indicators,
}

/// Live keyboard preview state when editing Caps Lock & Fn Layer Indicators.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IndicatorPreview {
    Off,
    Caps,
    Fn(u8),
}

/// Which colour slot the left `Colours` picker edits in Custom `libhmk` Lighting Studio.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LibhmkColorSlot {
    BaseA,
    BaseB,
    PaintBrush,
    LayerA,
    LayerB,
    IndCaps,
    IndFn(u8),
    IndGroupNav,
    IndGroupFkey,
    IndGroupMedia,
    IndGroupSys,
}

impl LibhmkColorSlot {
    pub fn is_indicator(self) -> bool {
        matches!(
            self,
            Self::IndCaps | Self::IndFn(_) | Self::IndGroupNav | Self::IndGroupFkey | Self::IndGroupMedia | Self::IndGroupSys
        )
    }
}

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

#[derive(Clone)]
pub enum BackupKind {
    Custom(Box<LibhmkBackup>),
    Stock(Box<madctl::backup::Backup>),
    Invalid(String),
}

#[derive(Clone)]
pub struct BackupEntry {
    pub path: PathBuf,
    pub filename: String,
    pub size_bytes: u64,
    pub modified_epoch: u64,
    pub modified_label: String,
    pub kind: BackupKind,
}

struct CustomRestoreDone {
    status: LibhmkStatus,
    switch_types: Option<Vec<u8>>,
    reboot_note: bool,
}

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
pub enum LightMenu { AllEffects, FamilyLook }

pub struct ColorDrag {
    pub target: ColorTarget,
    pub part: ColorPart,
}

/// Convert RGB (0-255) to HSV: hue 0..360, saturation 0..1, value 0..1.
pub fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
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
    let (h, s, v) = (h.rem_euclid(360.0), s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Val { None, Same(f32), Mixed(f32, f32) }

impl Val {
    pub fn get(self) -> Option<f32> {
        match self { Self::Same(v) => Some(v), _ => None }
    }
    pub fn thumb(self) -> Option<f32> {
        match self { Self::Same(v) | Self::Mixed(v, _) => Some(v), Self::None => None }
    }
}

pub struct Toast {
    id: u64,
    pub error: bool,
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialog { Review, CustomReview, Calibrate, FlashFirmware }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyGroup { Wasd, Alphas, Modifiers }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FocusArea { Rail(usize), Sidebar(usize), Keyboard, PrimaryAction }

struct Loaded {
    perf: Perf,
    cal: Option<Vec<u8>>,
    light_locked: bool,
    active_base: Option<Layer>,
}

pub struct Calib {
    pub progress: CalProgress,
    pub started: Instant,
    pub partial: bool,
    pub preview: bool,
}

pub struct SliderDrag {
    pub field: Field,
    pub vertical: bool,
}

type HealthReading = Option<(BoardHealth, Option<f64>)>;

pub struct Leiifa {
    worker: Worker,
    pub conn: ConnInfo,
    seen_session: u64,
    read_task: Option<Task<Loaded>>,
    apply_task: Option<Task<ApplyReport>>,
    cal_start_task: Option<Task<()>>,
    cal_finish_task: Option<Task<Vec<u8>>>,
    pub drafts: Drafts,
    pub light_locked: bool,
    pub main_hsv: (f32, f32, f32),
    pub paint_color: Rgb,
    pub paint_hsv: (f32, f32, f32),
    pub color_drag: Option<ColorDrag>,
    pub color_bounds: ColorBoundsMap,
    pub hex_editing: Option<(ColorTarget, String)>,
    pub rgb_editing: Option<(ColorTarget, u8, String)>,
    pub color_hex_mode: bool,
    pub light_menu: Option<LightMenu>,
    pub menu_bounds: Rc<RefCell<HashMap<LightMenu, Bounds<Pixels>>>>,
    pub cal_status: Option<Vec<u8>>,
    pub calib: Option<Calib>,
    pub cal_targets: BTreeSet<usize>,
    pub swing: SwingMeter,
    pub switch_by_type: bool,
    pub live: Option<Vec<LiveKey>>,
    pub live_reads: u64,
    pub page: Page,
    pub selected: BTreeSet<usize>,
    drag: Option<bool>,
    pub slider: Option<SliderDrag>,
    pub slider_bounds: Rc<RefCell<HashMap<Field, Bounds<Pixels>>>>,
    pub editing: Option<(Field, String)>,
    pub split_ui: bool,
    pub white: bool,
    pub accent_hex_editing: Option<String>,
    pub sidebar_open: bool,
    pub sidebar_overlay: bool,
    pub toasts: Vec<Toast>,
    next_toast: u64,
    pub dialog: Option<Dialog>,
    pub art: SwitchArt,
    pub focus: FocusHandle,
    pub help_hover: Option<HelpKey>,
    pub help_pinned: Option<HelpKey>,
    pub help_bounds: Rc<RefCell<HashMap<HelpKey, Bounds<Pixels>>>>,
    pub help_h: Rc<std::cell::Cell<f32>>,
    pub help_anim: usize,
    pub page_anim: usize,
    pub sb_anim: usize,
    pub sb_from: f32,
    pub nav_anim: usize,
    pub nav_from: Option<usize>,
    pub ov_anim: usize,
    pub dlg_anim: usize,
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
    // ---- Custom libhmk (8 kHz + Layered RGB + Indicators + Studio)
    pub libhmk: Option<LibhmkStatus>,
    pub libhmk_stored: Option<LibhmkStatus>,
    pub libhmk_undo: Vec<LibhmkStatus>,
    pub libhmk_redo: Vec<LibhmkStatus>,
    libhmk_drag_base: Option<LibhmkStatus>,
    libhmk_op: Option<LibhmkOp>,
    pub libhmk_rgb_layer: usize,
    pub libhmk_studio_mode: LibhmkStudioMode,
    pub libhmk_ind_preview: IndicatorPreview,
    pub libhmk_preset_menu_open: bool,
    pub libhmk_preset_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub libhmk_paint_color: RgbColor,
    pub libhmk_layer: u8,
    pub libhmk_extra_layers: [bool; 4],
    pub libhmk_remap_subtab: u8,
    pub libhmk_adv_kind: u8,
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
    pub libhmk_macro_mode: u8,
    pub libhmk_macro_delay: u16,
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
    pub libhmk_cal: Option<(BTreeSet<usize>, BTreeSet<usize>)>,
    pub libhmk_switch_types: [u8; NUM_KEYS],
    pub libhmk_recal_needed: BTreeSet<usize>,
    libhmk_task: Option<Task<LibhmkStatus>>,
    libhmk_sw_task: Option<Task<()>>,
    health_task: Option<Task<HealthReading>>,
    pub health_busy: bool,
    fw_task: Option<Task<String>>,
    pub fw_progress: Arc<Mutex<Option<String>>>,
    pub fw_confirm: Option<(FirmwareSlot, ParsedIap, String)>,
    pub fw_slot_paths: [Option<PathBuf>; 2],
    pub fw_custom_best: Option<FirmwareCandidate>,
    pub default_stock_backup_exists: bool,
    pub update_check_busy: bool,
    pub update_dl_busy: bool,
    pub update_status: Option<Result<ReleaseCheck, String>>,
    pub custom_fw_version: Option<String>,
    cal_key_lock: Option<CalKeyLock>,
    win_active: bool,
    pub backups: Vec<BackupEntry>,
    pub backup_selected: Option<PathBuf>,
    pub backup_confirm: Option<String>,
    backup_save_task: Option<Task<PathBuf>>,
    backup_restore_custom_task: Option<Task<CustomRestoreDone>>,
    backup_restore_stock_task: Option<Task<Vec<String>>>,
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
    pub focus_area: Option<FocusArea>,
    pub kb_focus_key: Option<usize>,
    pub compact_tooltip: Option<&'static str>,
    pub compact_nav_bounds: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    pub profile_menu_open: bool,
    pub profile_menu_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
}

pub type HelpKey = (help::Topic, u8);

pub fn idx_of_label(label: &str) -> Option<usize> {
    LAYOUT.iter().find(|k| k.label == label).map(|k| proto::key_index(k.row as usize, k.col as usize))
}

pub fn all_keys() -> BTreeSet<usize> {
    LAYOUT.iter().map(|k| proto::key_index(k.row as usize, k.col as usize)).collect()
}

fn led_to_matrix(led_idx: usize) -> Option<usize> {
    LAYOUT.get(led_idx).map(|pk| proto::key_index(pk.row as usize, pk.col as usize))
}

fn appdata_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Leiifa60-HE").join(name))
}

fn write_appdata_file(name: &str, content: &str) {
    if let Some(path) = appdata_file(name) {
        let _ = iap::atomic_write(&path, content.as_bytes());
    }
}

fn load_custom_fw_version() -> Option<String> {
    let raw = std::fs::read_to_string(appdata_file("custom_fw_version.txt")?).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn load_profiles_meta() -> [ProfileMeta; 4] {
    let mut out = default_profiles_meta();
    if let Some(path) = appdata_file("profiles.json")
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
    if let Ok(json) = serde_json::to_string_pretty(meta) {
        write_appdata_file("profiles.json", &json);
    }
}

fn load_libhmk_switch_types() -> [u8; NUM_KEYS] {
    let mut out = [perf::MODEL_SWITCH_TYPE; NUM_KEYS];
    if let Some(path) = appdata_file("switch_types.txt")
        && let Ok(raw) = std::fs::read_to_string(path)
    {
        for (slot, tok) in out.iter_mut().zip(raw.split_whitespace()) {
            if let Ok(id) = tok.parse::<u8>() && madctl::switches::get(id).is_some() {
                *slot = id;
            }
        }
    }
    out
}

fn save_libhmk_switch_types(types: &[u8; NUM_KEYS]) {
    let body = types.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" ");
    write_appdata_file("switch_types.txt", &format!("{body}\n"));
}

pub fn backups_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && !dir.components().any(|c| c.as_os_str() == "target")
    {
        return dir.join("backups");
    }
    PathBuf::from("backups")
}

fn civil_from_unix_secs(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let (hour, min, sec) = ((rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d, hour, min, sec)
}

#[cfg(windows)]
fn local_timestamp_strings() -> (String, String) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin { year: u16, month: u16, day_of_week: u16, day: u16, hour: u16, minute: u16, second: u16, millis: u16 }
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GetLocalTime(lp: *mut SystemTimeWin); }
    let mut st = SystemTimeWin::default();
    unsafe { GetLocalTime(&mut st); }
    (
        format!("{:04}{:02}{:02}-{:02}{:02}{:02}", st.year, st.month, st.day, st.hour, st.minute, st.second),
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", st.year, st.month, st.day, st.hour, st.minute, st.second),
    )
}

#[cfg(not(windows))]
fn local_timestamp_strings() -> (String, String) {
    let secs = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, mo, d, h, mi, s) = civil_from_unix_secs(secs);
    (format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}"), format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"))
}

fn format_epoch_label(secs: u64) -> String {
    if secs == 0 {
        return "Unknown date".into();
    }
    let (y, mo, d, h, mi, _) = civil_from_unix_secs(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02} UTC")
}

pub fn stock_backup_summary(b: &madctl::backup::Backup) -> String {
    let rt_keys = b.rt.iter().filter(|r| r.on).count();
    let macros = b.macros.as_ref().map_or(0, |v| v.iter().filter(|m| !m.is_empty()).count());
    let adv = b.dks.as_ref().map_or(0, Vec::len) + b.tap_dance.as_ref().map_or(0, Vec::len) + b.key_pairs.as_ref().map_or(0, Vec::len);
    let light_name = b.lighting.as_ref().map(|l| l.light_info.effect.plain_name()).unwrap_or_else(|| "Unknown".into());
    format!(
        "HE {} · {rt_keys} RT {} · {adv} Advanced · {macros} {} · Lighting: {light_name}",
        b.he_version,
        if rt_keys == 1 { "key" } else { "keys" },
        if macros == 1 { "Macro" } else { "Macros" }
    )
}

pub fn scan_backups() -> Vec<BackupEntry> {
    let Ok(rd) = std::fs::read_dir(backups_dir()) else { return Vec::new() };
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
        let kind = match std::fs::read_to_string(&path) {
            Ok(raw) => {
                if let Ok(custom) = serde_json::from_str::<LibhmkBackup>(&raw) {
                    match custom.validate() {
                        Ok(()) => BackupKind::Custom(Box::new(custom)),
                        Err(e) => BackupKind::Invalid(format!("Invalid LeiifaMLv2 backup: {e:#}")),
                    }
                } else if let Ok(stock) = serde_json::from_str::<madctl::backup::Backup>(&raw) {
                    BackupKind::Stock(Box::new(stock))
                } else {
                    BackupKind::Invalid("Unrecognized JSON backup format.".into())
                }
            }
            Err(e) => BackupKind::Invalid(format!("Could not read file: {e}")),
        };
        entries.push(BackupEntry { path, filename, size_bytes, modified_epoch, modified_label: format_epoch_label(modified_epoch), kind });
    }
    entries.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch).then_with(|| b.filename.cmp(&a.filename)));
    entries
}

/// Temporarily swallows OS keyboard input while calibrating so pressing Win/Alt+Tab/Esc
/// never leaves the app. Automatically unhooks on `Drop`.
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
    struct KbdLlHookStruct { vk_code: u32, scan_code: u32, flags: u32, time: u32, extra: usize }
    #[repr(C)]
    struct Msg { hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize, time: u32, pt_x: i32, pt_y: i32, lprivate: u32 }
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
                    if vk < 256 { BLOCKED_VK[vk].store(true, Ordering::Relaxed); }
                    return 1;
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    let was = vk < 256 && BLOCKED_VK[vk].swap(false, Ordering::Relaxed);
                    if was || matches!(vk, VK_LWIN | VK_RWIN | VK_APPS) { return 1; }
                }
                _ => {}
            }
        }
        unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
    }

    pub struct CalKeyLock { tid: u32, handle: Option<std::thread::JoinHandle<()>> }
    impl CalKeyLock {
        pub fn acquire() -> Option<Self> {
            let (tx, rx) = std::sync::mpsc::sync_channel::<Option<u32>>(1);
            let handle = std::thread::Builder::new()
                .name("cal-key-lock".into())
                .spawn(move || {
                    for s in &BLOCKED_VK { s.store(false, Ordering::Relaxed); }
                    unsafe {
                        let mut msg: Msg = std::mem::zeroed();
                        PeekMessageW(&mut msg, null_mut(), 0, 0, 0);
                        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_kb_proc), GetModuleHandleW(null()), 0);
                        if hook.is_null() { let _ = tx.send(None); return; }
                        let _ = tx.send(Some(GetCurrentThreadId()));
                        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
                        UnhookWindowsHookEx(hook);
                    }
                    for s in &BLOCKED_VK { s.store(false, Ordering::Relaxed); }
                })
                .ok()?;
            match rx.recv().ok().flatten() {
                Some(tid) => Some(Self { tid, handle: Some(handle) }),
                None => { let _ = handle.join(); None }
            }
        }
    }
    impl Drop for CalKeyLock {
        fn drop(&mut self) {
            unsafe { PostThreadMessageW(self.tid, WM_QUIT, 0, 0); }
            if let Some(h) = self.handle.take() { let _ = h.join(); }
        }
    }
}

#[cfg(not(windows))]
mod cal_lock {
    pub struct CalKeyLock;
    impl CalKeyLock { pub fn acquire() -> Option<Self> { None } }
}

use cal_lock::CalKeyLock;

fn fold_mm_val(mut iter: impl Iterator<Item = f32>, empty: Val) -> Val {
    let Some(first) = iter.next() else { return empty };
    let (lo, hi) = iter.fold((first, first), |(a, b), v| (a.min(v), b.max(v)));
    if draft::same_mm(lo, hi) { Val::Same(first) } else { Val::Mixed(lo, hi) }
}

fn adv_hits_key(a: &AdvancedKey, k: u8) -> bool {
    a.key == k || matches!(a.data, AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k)
}

fn drag_frac(pos: gpui::Point<Pixels>, b: Bounds<Pixels>, vertical: bool) -> f32 {
    if vertical {
        (f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0)).clamp(0.0, 1.0)
    } else {
        (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0)
    }
}

fn hsv_from_drag(part: ColorPart, pos: gpui::Point<Pixels>, b: Bounds<Pixels>, (mut h, mut s, mut v): (f32, f32, f32)) -> (f32, f32, f32) {
    let fx = drag_frac(pos, b, false);
    let fy = drag_frac(pos, b, true);
    match part {
        ColorPart::Sv => { s = fx; v = 1.0 - fy; }
        ColorPart::Hue => {
            h = fx * 359.5;
            if s < 0.01 && v < 0.01 { s = 1.0; v = 1.0; }
        }
    }
    (h, s, v)
}

impl Leiifa {
    fn new(cx: &mut Context<Self>, opts: LaunchOpts) -> Self {
        let LaunchOpts { page, preselect, white, preview_cal, init_layer, init_macros, init_adv } = opts;
        let (wtx, mut wrx) = futures::channel::mpsc::unbounded::<()>();
        let worker = Worker::new(move || { let _ = wtx.unbounded_send(()); });
        cx.spawn(async move |this, cx| {
            while wrx.next().await.is_some() {
                while wrx.try_recv().is_ok() {}
                if this.update(cx, |s, cx| s.on_wake(cx)).is_err() { break; }
            }
        }).detach();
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
                connected: false, product: String::new(), he_version: String::new(),
                caps: madctl::features::firmware::UNKNOWN, error: None, override_unverified: false,
                session: 0, usb_mode: UsbMode::Disconnected,
            },
            seen_session: 0,
            read_task: None, apply_task: None, cal_start_task: None, cal_finish_task: None,
            drafts: Drafts::new(),
            light_locked: false,
            main_hsv: (300.0, 0.9, 0.15),
            paint_color: lighting::PRESET_COLORS[8],
            paint_hsv: rgb_to_hsv(lighting::PRESET_COLORS[8]),
            color_drag: None,
            color_bounds: Rc::new(RefCell::new(HashMap::new())),
            hex_editing: None, rgb_editing: None, color_hex_mode: false,
            light_menu: None, menu_bounds: Rc::new(RefCell::new(HashMap::new())),
            cal_status: None, calib: None, cal_targets: BTreeSet::new(),
            swing: SwingMeter::new(), switch_by_type: false,
            live: None, live_reads: 0, page, selected, drag: None,
            slider: None, slider_bounds: Rc::new(RefCell::new(HashMap::new())),
            editing: None, split_ui: false, white, accent_hex_editing: None,
            sidebar_open: true, sidebar_overlay: false,
            toasts: Vec::new(), next_toast: 0, dialog: None,
            art: SwitchArt::load(), focus: cx.focus_handle(),
            help_hover: None, help_pinned: None,
            help_bounds: Rc::new(RefCell::new(HashMap::new())),
            help_h: Rc::new(std::cell::Cell::new(0.0)),
            help_anim: 0, page_anim: 0, sb_anim: 0, sb_from: 0.0,
            nav_anim: 0, nav_from: None, ov_anim: 0, dlg_anim: 0,
            active_layer: init_layer.unwrap_or(Layer::WinBase),
            active_hw_base: None, layer_pinned_by_arg: init_layer.is_some(),
            remap_tab: if init_macros { remap::RemapTab::Macros } else { remap::RemapTab::Keys },
            remap_search: String::new(), remap_search_active: false, picker_open: [true; 6],
            active_macro: 0, macro_add_mode: remap::MacroAddMode::Tap, macro_delay_edit: None,
            adv_editor: None, adv_key_search: String::new(), adv_key_search_active: false,
            libhmk: None, libhmk_stored: None, libhmk_undo: Vec::new(), libhmk_redo: Vec::new(),
            libhmk_drag_base: None, libhmk_op: None,
            libhmk_rgb_layer: 0, libhmk_studio_mode: LibhmkStudioMode::Base, libhmk_ind_preview: IndicatorPreview::Off,
            libhmk_preset_menu_open: false, libhmk_preset_bounds: Rc::new(RefCell::new(None)),
            libhmk_paint_color: RgbColor::from_u32(0xFF_C4_00),
            libhmk_layer: 0, libhmk_extra_layers: [true, false, false, false],
            libhmk_remap_subtab: init_subtab,
            libhmk_adv_kind: init_adv.unwrap_or(0), libhmk_adv_editing: init_adv.is_some(),
            libhmk_socd_mode: 0, libhmk_socd_swap: false,
            libhmk_tap_kc: 0x27, libhmk_hold_kc: 0x7B,
            libhmk_dks_kc_light: 0x18, libhmk_dks_kc_deep: 0x7C, libhmk_tgl_kc: 0x7C,
            libhmk_tap_term: 180, libhmk_hold_other: true, libhmk_dks_bottom_mm: 3.20,
            libhmk_rt_split: false, libhmk_macro_mode: 2, libhmk_macro_delay: 20,
            libhmk_macro_draft: Vec::new(),
            libhmk_slider: None, libhmk_slider_bounds: Rc::new(RefCell::new(HashMap::new())),
            libhmk_num_editing: None, libhmk_color_slot: LibhmkColorSlot::BaseA,
            libhmk_hsv: rgb_to_hsv(Rgb::new(0xFF, 0xC4, 0x00)),
            libhmk_color_drag: None, libhmk_color_bounds: Rc::new(RefCell::new(HashMap::new())),
            libhmk_hex_editing: None, libhmk_rgb_editing: None,
            libhmk_fetch_failed: false, libhmk_confirm_action: None, libhmk_cal: None,
            libhmk_switch_types: load_libhmk_switch_types(), libhmk_recal_needed: BTreeSet::new(),
            libhmk_task: None, libhmk_sw_task: None, health_task: None, health_busy: false,
            fw_task: None, fw_progress: Arc::new(Mutex::new(None)),
            fw_confirm: None, fw_slot_paths: [FirmwareSlot::StockHe101.locate(), FirmwareSlot::CustomLibhmk.locate()],
            fw_custom_best: FirmwareSlot::CustomLibhmk.resolve_best(),
            default_stock_backup_exists: iap::app_default_stock_backup_path().is_file(),
            update_check_busy: false, update_dl_busy: false, update_status: None,
            custom_fw_version: load_custom_fw_version(), cal_key_lock: None, win_active: true,
            backups: initial_backups, backup_selected: initial_backup_sel, backup_confirm: None,
            backup_save_task: None, backup_restore_custom_task: None, backup_restore_stock_task: None,
            profile_meta: load_profiles_meta(), profile_editing: None, profile_icon_picker_open: false,
            libhmk_remap_search: String::new(), libhmk_remap_search_active: false, libhmk_picker_open: [true; 5],
            libhmk_drag_payload: None, libhmk_drag_origin: None, libhmk_drag_pos: None,
            libhmk_drag_active: false, libhmk_drag_hover_key: None,
            libhmk_adv_edit_slot: None, libhmk_curve_point: 1,
            focus_area: None, kb_focus_key: None, compact_tooltip: None,
            compact_nav_bounds: Rc::new(RefCell::new(HashMap::new())),
            profile_menu_open: false, profile_menu_bounds: Rc::new(RefCell::new(None)),
        }
        .with_preview_calibration(preview_cal, cx);
        if let Some(kind) = init_adv {
            this.open_new_adv_editor(kind);
        }
        this
    }

    fn with_preview_calibration(mut self, on: bool, cx: &mut Context<Self>) -> Self {
        if on {
            let targets = if self.selected.is_empty() { all_keys() } else { self.selected.clone() };
            let partial = targets != all_keys();
            self.calib = Some(Calib { progress: CalProgress::new(targets), started: Instant::now(), partial, preview: true });
            self.tick_while_calibrating(cx);
        }
        self
    }

    fn clear_text_edits(&mut self) {
        self.editing = None;
        self.hex_editing = None;
        self.rgb_editing = None;
        self.accent_hex_editing = None;
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
    }

    fn clear_all_inputs_and_menus(&mut self) {
        self.clear_text_edits();
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        self.remap_search_active = false;
        self.libhmk_remap_search_active = false;
        self.adv_key_search_active = false;
        self.macro_delay_edit = None;
    }

    fn clear_libhmk_session(&mut self) {
        self.libhmk = None;
        self.libhmk_stored = None;
        self.libhmk_undo.clear();
        self.libhmk_redo.clear();
        self.libhmk_drag_base = None;
        self.libhmk_op = None;
        self.libhmk_fetch_failed = false;
        self.libhmk_cal = None;
        self.libhmk_sw_task = None;
        self.health_task = None;
        self.health_busy = false;
    }

    fn apply_libhmk_status(&mut self, mut st: LibhmkStatus, force_replace: bool, reset_ui: bool) {
        if let Some(hw_sw) = st.switch_types
            && self.libhmk_switch_types != hw_sw
        {
            self.libhmk_switch_types = hw_sw;
            save_libhmk_switch_types(&self.libhmk_switch_types);
        }
        let prev_hz = (!reset_ui)
            .then(|| self.libhmk.as_ref().and_then(|cur| cur.measured_scan_hz))
            .flatten();
        if st.measured_scan_hz.is_none() && st.health.is_some() {
            st.measured_scan_hz = prev_hz;
        }
        let profile_changed = self.libhmk_stored.as_ref().is_some_and(|s| s.profile != st.profile);
        if reset_ui || self.libhmk_stored.is_none() || profile_changed {
            if reset_ui || profile_changed || self.libhmk_stored.is_none() {
                self.reset_libhmk_profile_ui();
            }
            self.libhmk_stored = Some(st.clone());
            self.libhmk = Some(st);
            self.libhmk_sync_hsv_from_status();
        } else if !force_replace && self.libhmk_is_dirty() {
            let cal = st.key_cal;
            let sw = st.switch_types;
            let health = st.health.take();
            let scan_hz = st.measured_scan_hz.take();
            self.libhmk_stored = Some(st);
            if let Some(d) = self.libhmk.as_mut() {
                d.key_cal = cal;
                d.switch_types = sw;
                d.health = health;
                if scan_hz.is_some() {
                    d.measured_scan_hz = scan_hz;
                }
            }
        } else {
            self.libhmk_stored = Some(st.clone());
            self.libhmk = Some(st);
            self.libhmk_sync_hsv_from_status();
        }
    }

    fn on_wake(&mut self, cx: &mut Context<Self>) {
        let mut changed = self.fw_task.is_some();
        let was_connected = self.conn.connected;
        let prev_mode = self.conn.usb_mode;
        let next_conn = self.worker.info();
        if next_conn.connected != self.conn.connected
            || next_conn.usb_mode != self.conn.usb_mode
            || next_conn.session != self.conn.session
            || next_conn.product != self.conn.product
            || next_conn.he_version != self.conn.he_version
            || next_conn.error != self.conn.error
            || next_conn.override_unverified != self.conn.override_unverified
        {
            changed = true;
        }
        self.conn = next_conn;
        if self.conn.usb_mode != prev_mode {
            self.sync_live();
        }
        if self.conn.usb_mode == UsbMode::CustomLibhmk {
            if prev_mode != UsbMode::CustomLibhmk {
                self.libhmk_fetch_failed = false;
                self.adv_editor = None;
                changed = true;
            }
            if (prev_mode != UsbMode::CustomLibhmk || (self.libhmk.is_none() && !self.libhmk_fetch_failed))
                && self.libhmk_task.is_none()
                && self.fw_task.is_none()
            {
                self.refresh_libhmk();
                changed = true;
            }
        } else if prev_mode == UsbMode::CustomLibhmk || self.libhmk.is_some() {
            self.clear_libhmk_session();
            self.live = None;
            self.libhmk_slider = None;
            self.libhmk_color_drag = None;
            self.clear_text_edits();
            self.libhmk_preset_menu_open = false;
            self.profile_menu_open = false;
            self.libhmk_adv_editing = false;
            self.libhmk_macro_draft.clear();
            self.libhmk_socd_swap = false;
            self.libhmk_confirm_action = None;
            self.sync_live();
            changed = true;
            if prev_mode == UsbMode::CustomLibhmk && self.fw_task.is_none() && self.conn.usb_mode == UsbMode::Disconnected {
                self.toast(true, "Keyboard disconnected", vec!["LeiifaMLv2 keyboard was unplugged.".into()], cx);
            }
        }
        if self.conn.connected && self.conn.session != self.seen_session {
            self.seen_session = self.conn.session;
            self.read_all();
            changed = true;
            if self.conn.session > 1 {
                self.toast(false, "Keyboard connected again", vec!["Read its settings again; your unsaved edits are kept.".into()], cx);
            }
        }
        if was_connected && !self.conn.connected {
            changed = true;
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
                self.toast(true, "Calibration stopped", vec!["The keyboard was unplugged while calibrating. Plug it in and calibrate again.".into()], cx);
            }
        }
        if let Some(r) = self.read_task.as_mut().and_then(|t| t.take()) {
            self.read_task = None;
            changed = true;
            match r {
                Ok(l) => {
                    let first_load = self.drafts.stored().is_none();
                    self.drafts.set_stored(l.perf);
                    self.cal_status = l.cal;
                    self.light_locked = l.light_locked;
                    self.active_hw_base = l.active_base;
                    if first_load && !self.layer_pinned_by_arg && let Some(base) = l.active_base {
                        self.active_layer = base;
                    }
                    self.sync_main_hsv(first_load);
                }
                Err(e) => self.toast(true, "Couldn't read the keyboard", vec![e], cx),
            }
        }
        if let Some(r) = self.apply_task.as_mut().and_then(|t| t.take()) {
            self.apply_task = None;
            changed = true;
            match r {
                Ok(report) => self.apply_done(report, cx),
                Err(e) => self.toast(true, "Nothing was written", vec![e], cx),
            }
        }
        if let Some(r) = self.cal_start_task.as_mut().and_then(|t| t.take()) {
            self.cal_start_task = None;
            changed = true;
            match r {
                Ok(()) => {
                    let targets = std::mem::take(&mut self.cal_targets);
                    let partial = targets != all_keys();
                    self.calib = Some(Calib { progress: CalProgress::new(targets), started: Instant::now(), partial, preview: false });
                    self.live = None;
                    self.worker.set_live_gap(Some(Duration::from_millis(perf::CALIBRATION_POLL_MS)));
                    self.sync_live();
                    self.tick_while_calibrating(cx);
                }
                Err(e) => self.toast(true, "Calibration didn't start", vec![e], cx),
            }
        }
        if let Some(r) = self.cal_finish_task.as_mut().and_then(|t| t.take()) {
            self.cal_finish_task = None;
            changed = true;
            match r {
                Ok(status) => self.calibration_done(status, cx),
                Err(e) => self.toast(true, "Finish and save failed", vec![e, "Calibration may still be running. Try Finish and save again.".into()], cx),
            }
        }
        if let Some(r) = self.libhmk_task.as_mut().and_then(|t| t.take()) {
            self.libhmk_task = None;
            changed = true;
            let op = self.libhmk_op.take().unwrap_or(LibhmkOp::Refresh);
            match r {
                Ok(st) => {
                    self.libhmk_fetch_failed = false;
                    if self.conn.usb_mode == UsbMode::CustomLibhmk {
                        match op {
                            LibhmkOp::Save { reboot_note } => {
                                self.apply_libhmk_status(st, true, false);
                                if reboot_note {
                                    self.toast(false, "Saved (reboot required)", vec!["Click Reboot Keyboard in General Settings (or replug USB) for polling-rate or XInput changes.".into()], cx);
                                } else {
                                    self.toast(false, "Saved to keyboard", vec![], cx);
                                }
                            }
                            LibhmkOp::SwitchProfile => self.apply_libhmk_status(st, true, true),
                            LibhmkOp::ResetProfile(p) => {
                                self.apply_libhmk_status(st, true, true);
                                self.toast(false, format!("Profile {} reset to defaults", p + 1), vec![], cx);
                            }
                            LibhmkOp::DuplicateProfile { src, dst } => {
                                self.apply_libhmk_status(st, false, false);
                                self.toast(false, format!("Copied Profile {} → Profile {}", src + 1, dst + 1), vec![], cx);
                            }
                            LibhmkOp::CalFinish => {
                                if let Some((targets, _)) = self.libhmk_cal.take() {
                                    for m_idx in targets { self.libhmk_recal_needed.remove(&m_idx); }
                                }
                                self.sync_live();
                                self.apply_libhmk_status(st, false, false);
                                self.toast(false, "Calibration saved", vec![], cx);
                            }
                            LibhmkOp::CalStart | LibhmkOp::Refresh | LibhmkOp::Reboot => {
                                self.apply_libhmk_status(st, false, false);
                            }
                        }
                        if self.libhmk.as_ref().is_some_and(|s| s.health.is_some() && s.measured_scan_hz.is_none())
                            && !self.health_busy
                            && !self.calibrating()
                        {
                            self.refresh_board_health(cx);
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
        if let Some(r) = self.libhmk_sw_task.as_mut().and_then(|t| t.take()) {
            self.libhmk_sw_task = None;
            changed = true;
            if let Err(e) = r {
                self.toast(true, "Could not save switch types to keyboard", vec![e], cx);
            }
        }
        if let Some(r) = self.health_task.as_mut().and_then(|t| t.take()) {
            self.health_task = None;
            self.health_busy = false;
            changed = true;
            match r {
                Ok(Some((health, scan_hz))) => {
                    if let Some(d) = self.libhmk.as_mut() {
                        d.health = Some(health);
                        d.measured_scan_hz = scan_hz;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if self.conn.usb_mode == UsbMode::CustomLibhmk {
                        self.toast(true, "Could not read board health", vec![e], cx);
                    }
                }
            }
        }
        if let Some(r) = self.fw_task.as_mut().and_then(|t| t.take()) {
            self.fw_task = None;
            changed = true;
            *self.fw_progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
            self.drafts = Drafts::new();
            self.clear_libhmk_session();
            self.libhmk_recal_needed.clear();
            self.adv_editor = None;
            self.sync_live();
            self.default_stock_backup_exists = iap::app_default_stock_backup_path().is_file();
            match r {
                Ok(summary) => {
                    self.custom_fw_version = load_custom_fw_version();
                    self.toast(false, "Firmware update complete", vec![summary], cx);
                    self.reconnect(cx);
                }
                Err(e) => self.toast(true, "Firmware update failed", vec![e], cx),
            }
        }
        if let Some(r) = self.backup_save_task.as_mut().and_then(|t| t.take()) {
            self.backup_save_task = None;
            changed = true;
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
        if let Some(r) = self.backup_restore_custom_task.as_mut().and_then(|t| t.take()) {
            self.backup_restore_custom_task = None;
            changed = true;
            match r {
                Ok(CustomRestoreDone { status: st, switch_types: sw_opt, reboot_note }) => {
                    if let Some(sw) = sw_opt && sw.len() == NUM_KEYS {
                        for (i, &id) in sw.iter().enumerate() {
                            if madctl::switches::get(id).is_some() { self.libhmk_switch_types[i] = id; }
                        }
                        save_libhmk_switch_types(&self.libhmk_switch_types);
                    }
                    self.apply_libhmk_status(st, true, true);
                    let mut lines = vec!["All 4 profiles, lighting, macros, and settings have been restored.".into()];
                    if reboot_note {
                        lines.push("Click Reboot Keyboard in General Settings (or replug USB) for polling-rate / Gamepad changes.".into());
                    }
                    self.toast(false, "Backup restored to keyboard", lines, cx);
                }
                Err(e) => self.toast(true, "Restore failed", vec![e], cx),
            }
        }
        if let Some(r) = self.backup_restore_stock_task.as_mut().and_then(|t| t.take()) {
            self.backup_restore_stock_task = None;
            changed = true;
            match r {
                Ok(log) => { self.read_all(); self.toast(false, "Backup restored to keyboard", log, cx); }
                Err(e) => self.toast(true, "Restore failed", vec![e], cx),
            }
        }
        if let Some(l) = self.worker.take_live() {
            if self.conn.usb_mode != UsbMode::CustomLibhmk && self.page == Page::Switch && self.calib.is_none() {
                self.swing.update(&l);
            }
            if let Some(c) = &mut self.calib { c.progress.update(&l); }
            if let Some((targets, pressed)) = &mut self.libhmk_cal {
                let hd_analog = self.libhmk.as_ref().is_some_and(|s| s.supports_actuation_hd());
                for (led_idx, pk) in LAYOUT.iter().enumerate().take(NUM_KEYS) {
                    let i = proto::key_index(pk.row as usize, pk.col as usize);
                    if targets.contains(&i) && let Some(k) = l.get(i) {
                        let reached = if hd_analog {
                            let travel = madctl::switches::get(self.libhmk_switch_types[led_idx]).map_or(3.5, |s| s.travel_max);
                            k.depth >= travel * 0.90
                        } else {
                            k.status >= 235
                        };
                        if reached { pressed.insert(i); }
                    }
                }
            }
            self.live = Some(l);
            self.live_reads += 1;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn wants_live(page: Page, calibrating: bool, usb_mode: UsbMode, libhmk_remap_subtab: u8) -> bool {
        if usb_mode == UsbMode::CustomLibhmk {
            calibrating || matches!(page, Page::Quick | Page::Actuation) || (page == Page::Remap && libhmk_remap_subtab == 1)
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
        if !want { self.live = None; }
    }

    fn tick_while_calibrating(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if !this.update(cx, |s, cx| { cx.notify(); s.calib.is_some() }).unwrap_or(false) { break; }
        }).detach();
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
        self.read_task.is_some() || self.apply_task.is_some() || self.cal_start_task.is_some()
            || self.cal_finish_task.is_some() || self.libhmk_task.is_some() || self.libhmk_sw_task.is_some()
            || self.fw_task.is_some() || self.backup_save_task.is_some()
            || self.backup_restore_custom_task.is_some() || self.backup_restore_stock_task.is_some()
    }

    // ------------------------------------------------------------ Backups

    pub fn refresh_backups(&mut self) {
        self.backups = scan_backups();
        if self.backup_selected.as_ref().is_none_or(|sel| !self.backups.iter().any(|b| &b.path == sel)) {
            self.backup_selected = self.backups.first().map(|b| b.path.clone());
        }
    }

    pub fn save_backup_now(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() { return; }
        self.backup_confirm = None;
        let dir = backups_dir();
        let (file_stamp, created_at) = local_timestamp_strings();
        if self.conn.usb_mode == UsbMode::CustomLibhmk {
            let sw = self.libhmk_switch_types;
            self.backup_save_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
                let backup = dev.read_full_backup(Some(sw), created_at)?;
                let path = dir.join(format!("custom-libhmk-{file_stamp}.json"));
                iap::atomic_write(&path, serde_json::to_string_pretty(&backup)?.as_bytes())?;
                Ok(path)
            }));
            cx.notify();
        } else if self.conn.connected {
            self.backup_save_task = Some(self.worker.spawn(move |kb, _| {
                let backup = madctl::backup::read_all(kb)?;
                let path = dir.join(format!("stock-he101-{file_stamp}.json"));
                iap::atomic_write(&path, serde_json::to_string_pretty(&backup)?.as_bytes())?;
                Ok(path)
            }));
            cx.notify();
        } else {
            self.toast(true, "Keyboard not connected", vec!["Plug in your keyboard to save a backup.".into()], cx);
        }
    }

    pub fn restore_selected_backup(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() { return; }
        let Some(entry) = self.backup_selected.as_ref().and_then(|p| self.backups.iter().find(|b| &b.path == p)).cloned() else { return };
        self.backup_confirm = None;
        match entry.kind {
            BackupKind::Custom(backup) => {
                if self.conn.usb_mode != UsbMode::CustomLibhmk {
                    self.toast(true, "Firmware mode mismatch", vec!["Switch to LeiifaMLv2 in General Settings to restore a LeiifaMLv2 backup.".into()], cx);
                    return;
                }
                let reboot_note = self.libhmk_stored.as_ref().map(|s| s.options).is_some_and(|o| {
                    o.high_polling_rate_enabled != backup.options.high_polling_rate_enabled || o.xinput_enabled != backup.options.xinput_enabled
                });
                let sw_opt = backup.switch_types.clone();
                self.backup_restore_custom_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
                    dev.restore_full_backup(&backup)?;
                    Ok(CustomRestoreDone { status: dev.read_status()?, switch_types: sw_opt, reboot_note })
                }));
                cx.notify();
            }
            BackupKind::Stock(backup) => {
                if self.conn.usb_mode != UsbMode::StockHe101 || !self.can_write() {
                    self.toast(true, "Cannot restore Stock backup right now", vec!["Connect your keyboard on Stock HE 1.01 firmware with writes enabled.".into()], cx);
                    return;
                }
                self.backup_restore_stock_task = Some(self.worker.spawn(move |kb, caps| madctl::backup::write_all(kb, caps, &backup)));
                cx.notify();
            }
            BackupKind::Invalid(err) => self.toast(true, "Invalid backup file", vec![err], cx),
        }
    }

    pub fn delete_backup_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.backup_confirm = None;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match std::fs::remove_file(path) {
            Ok(()) => { self.refresh_backups(); self.toast(false, "Backup deleted", vec![name], cx); }
            Err(e) => self.toast(true, "Could not delete backup", vec![format!("{e}")], cx),
        }
    }

    // ------------------------------------------------------------ Profile Names & Icons

    pub fn profile_name(&self, idx: usize) -> &str {
        self.profile_meta.get(idx).map(|m| m.name.as_str()).unwrap_or("Profile")
    }

    pub fn profile_icon(&self, idx: usize) -> &'static str {
        PROFILE_ICONS[self.profile_meta.get(idx).map_or(0, |m| m.icon_idx) % PROFILE_ICONS.len()].1
    }

    pub fn start_profile_rename(&mut self, idx: usize) {
        let idx = idx.min(3);
        self.clear_all_inputs_and_menus();
        self.profile_editing = Some((idx, self.profile_meta[idx].name.clone()));
    }

    pub fn commit_profile_rename(&mut self) {
        if let Some((idx, raw)) = self.profile_editing.take() && idx < 4 {
            let trimmed = raw.trim();
            let name = if trimmed.is_empty() { format!("Profile {}", idx + 1) } else { trimmed.chars().take(24).collect() };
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

    // ------------------------------------------------------------ Drag-Drop, Right-Click & Click-to-Edit

    pub fn libhmk_start_drag(&mut self, payload: LibhmkDragPayload, pos: gpui::Point<Pixels>) {
        if self.busy() || self.calibrating() { return; }
        self.libhmk_drag_payload = Some(payload);
        self.libhmk_drag_origin = Some(pos);
        self.libhmk_drag_pos = Some(pos);
        self.libhmk_drag_active = false;
        self.libhmk_drag_hover_key = None;
    }

    pub fn libhmk_update_drag(&mut self, pos: gpui::Point<Pixels>) -> bool {
        if self.libhmk_drag_payload.is_none() { return false; }
        self.libhmk_drag_pos = Some(pos);
        if !self.libhmk_drag_active && let Some(orig) = self.libhmk_drag_origin {
            let (dx, dy) = (f32::from(pos.x - orig.x), f32::from(pos.y - orig.y));
            if dx * dx + dy * dy >= 36.0 { self.libhmk_drag_active = true; }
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
        if !self.libhmk_drag_active || led_idx >= NUM_KEYS { return false; }
        let Some(payload) = self.libhmk_drag_payload else { return false };
        self.libhmk_clear_drag();
        if self.busy() || self.calibrating() || self.conn.usb_mode != UsbMode::CustomLibhmk { return false; }
        let Some(prof) = self.libhmk.as_ref().map(|s| s.profile) else { return false };
        match payload {
            LibhmkDragPayload::Keycode(code) => {
                let layer = (self.libhmk_layer as usize).min(NUM_LAYERS - 1);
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
        if self.conn.usb_mode != UsbMode::CustomLibhmk || self.busy() || self.calibrating() || led_idx >= NUM_KEYS || self.page != Page::Remap {
            return;
        }
        let Some(prof) = self.libhmk.as_ref().map(|s| s.profile) else { return };
        match self.libhmk_remap_subtab {
            0 => {
                let layer = (self.libhmk_layer as usize).min(NUM_LAYERS - 1);
                if let Some(mut next) = self.libhmk.as_ref().map(|s| s.keymaps[layer]) {
                    let target = if layer == 0 { libhmk_ui::default_main_keycode(led_idx) } else { 0x01 };
                    if next[led_idx] != target {
                        next[led_idx] = target;
                        self.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                    }
                }
            }
            1 => {
                if let Some(mut next) = self.libhmk.as_ref().map(|s| s.gamepad_buttons) && next[led_idx] != 0 {
                    next[led_idx] = 0;
                    self.libhmk_set_gamepad_buttons(prof, next, cx);
                }
            }
            2 => {
                let layer = self.libhmk_layer.min(3);
                if let Some(s) = self.libhmk.as_ref().and_then(|st| {
                    st.advanced_keys.iter().position(|ak| ak.layer == layer && ak.key == led_idx as u8 && matches!(ak.data, AdvancedKeyData::Macro { .. }))
                }) {
                    self.libhmk_delete_macro_slot(s as u8, cx);
                }
            }
            _ => {}
        }
    }

    pub fn libhmk_load_macro_for_edit(&mut self, layer: u8, key: u8, head: u8, cx: &mut Context<Self>) {
        let Some(nodes) = self.libhmk.as_ref().map(|s| s.macros) else { return };
        self.libhmk_layer = layer.min(3);
        if self.libhmk_layer > 0 { self.libhmk_extra_layers[self.libhmk_layer as usize] = true; }
        self.selected.clear();
        if let Some(m) = led_to_matrix(key as usize) { self.selected.insert(m); }
        self.libhmk_macro_draft = libhmk_ui::read_macro_chain(&nodes, head);
        cx.notify();
    }

    pub fn libhmk_load_advanced_for_edit(&mut self, slot_idx: usize, ak: AdvancedKey, cx: &mut Context<Self>) {
        let layer = ak.layer.min(3);
        if let AdvancedKeyData::Macro { head } = ak.data {
            self.libhmk_remap_subtab = 2;
            self.set_page(Page::Remap);
            self.libhmk_load_macro_for_edit(layer, ak.key, head, cx);
            return;
        }
        self.libhmk_layer = layer;
        if layer > 0 { self.libhmk_extra_layers[layer as usize] = true; }
        self.selected.clear();
        if let Some(m) = led_to_matrix(ak.key as usize) { self.selected.insert(m); }
        self.libhmk_socd_swap = false;
        match ak.data {
            AdvancedKeyData::NullBind { secondary_key, behavior, .. } => {
                if let Some(m2) = led_to_matrix(secondary_key as usize) { self.selected.insert(m2); }
                if behavior == 4 {
                    self.libhmk_adv_kind = 0;
                } else {
                    self.libhmk_adv_kind = 1;
                    self.libhmk_socd_mode = behavior.min(4);
                    self.libhmk_socd_swap = ak.key > secondary_key;
                }
            }
            AdvancedKeyData::Dks { keycodes, bottom_out_point, .. } => {
                self.libhmk_adv_kind = 2;
                self.libhmk_dks_kc_light = keycodes[0];
                self.libhmk_dks_kc_deep = keycodes[1];
                self.libhmk_dks_bottom_mm = madctl::libhmk::display_mm_for(bottom_out_point, self.libhmk_key_travel(ak.key as usize));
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

    pub fn flashing(&self) -> bool { self.fw_task.is_some() }
    pub fn fw_progress_text(&self) -> Option<String> { self.fw_progress.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    pub fn libhmk_saving(&self) -> bool { matches!(self.libhmk_op, Some(LibhmkOp::Save { .. })) }

    // ------------------------------------------------------------ libhmk Drafts + Diff + Indicators

    pub fn libhmk_is_dirty(&self) -> bool {
        matches!((&self.libhmk_stored, &self.libhmk), (Some(s), Some(d)) if !s.settings_eq(d))
    }

    pub fn libhmk_change_count(&self) -> usize {
        match (&self.libhmk_stored, &self.libhmk) { (Some(s), Some(d)) => s.change_count(d), _ => 0 }
    }

    fn libhmk_rgb_non_tachyon_dirty(s: &LibhmkStatus, d: &LibhmkStatus) -> bool {
        let global_other = match (s.rgb, d.rgb) {
            (Some(a), Some(b)) => {
                a.brightness != b.brightness || a.brightness_unlock != b.brightness_unlock
                    || a.preset_id != b.preset_id || a.base_mode != b.base_mode || a.base_dir != b.base_dir
                    || a.base_color_a != b.base_color_a || a.base_color_b != b.base_color_b
            }
            (None, None) => false,
            _ => true,
        };
        global_other || s.layers != d.layers || s.per_key != d.per_key
    }

    fn libhmk_macros_dirty(s: &LibhmkStatus, d: &LibhmkStatus) -> bool {
        s.macros != d.macros
            || s.advanced_keys.iter().zip(d.advanced_keys.iter()).any(|(a, b)| {
                a != b && (matches!(a.data, AdvancedKeyData::Macro { .. }) || matches!(b.data, AdvancedKeyData::Macro { .. }))
            })
    }

    fn libhmk_advanced_non_macro_dirty(s: &LibhmkStatus, d: &LibhmkStatus) -> bool {
        s.advanced_keys.iter().zip(d.advanced_keys.iter()).any(|(a, b)| {
            a != b && ((a.kind_id() != 0 && !matches!(a.data, AdvancedKeyData::Macro { .. }))
                || (b.kind_id() != 0 && !matches!(b.data, AdvancedKeyData::Macro { .. })))
        })
    }

    pub fn libhmk_change_summary(&self) -> Vec<String> {
        let (Some(s), Some(d)) = (&self.libhmk_stored, &self.libhmk) else { return Vec::new() };
        let mut lines = Vec::new();
        let (act_n, rt_n) = match (&s.actuation_hd, &d.actuation_hd) {
            (Some(sh), Some(dh)) => (
                (0..NUM_KEYS).filter(|&k| sh[k].act_5um != dh[k].act_5um).count(),
                (0..NUM_KEYS).filter(|&k| {
                    let (a, b) = (sh[k], dh[k]);
                    a.rt_down_5um != b.rt_down_5um || a.rt_up_5um != b.rt_up_5um || a.continuous != b.continuous
                }).count(),
            ),
            _ => (
                (0..NUM_KEYS).filter(|&k| s.actuation[k].actuation_point != d.actuation[k].actuation_point).count(),
                (0..NUM_KEYS).filter(|&k| {
                    let (a, b) = (s.actuation[k], d.actuation[k]);
                    a.rt_down != b.rt_down || a.rt_up != b.rt_up || a.continuous != b.continuous
                }).count(),
            ),
        };
        if act_n > 0 { lines.push(format!("Actuation point changed on {act_n} {}", if act_n == 1 { "key" } else { "keys" })); }
        if rt_n > 0 { lines.push(format!("Rapid Trigger changed on {rt_n} {}", if rt_n == 1 { "key" } else { "keys" })); }
        if s.rgb.map(|r| r.tachyon_mode) != d.rgb.map(|r| r.tachyon_mode) {
            lines.push(format!("Tachyon Mode {}", if d.rgb.is_some_and(|r| r.tachyon_mode) { "enabled" } else { "disabled" }));
        }
        if let (Some(a), Some(b)) = (s.perf_config, d.perf_config) {
            if a.anti_touch != b.anti_touch {
                lines.push(format!("Anti-accidental touch {}", if b.anti_touch { "enabled" } else { "disabled" }));
            }
            if a.hyper_tachyon != b.hyper_tachyon {
                lines.push(format!("Tachyon 2.0 {}", if b.hyper_tachyon { "enabled" } else { "disabled" }));
            }
            if a.tournament_safe != b.tournament_safe {
                lines.push(format!("Tournament Safe Mode {}", if b.tournament_safe { "enabled (1:1 compliance)" } else { "disabled" }));
            }
            if a.priority_key_mask != b.priority_key_mask {
                let n = b.priority_key_count();
                let m = b.priority_mux_count();
                lines.push(format!("Priority keys updated ({n} / 8 keys, {m} / 4 muxes)"));
            }
        }
        if Self::libhmk_rgb_non_tachyon_dirty(s, d) { lines.push("RGB lighting settings modified".into()); }
        if s.indicators != d.indicators { lines.push("Caps Lock & Fn indicator settings modified".into()); }
        let layer_n = (0..NUM_LAYERS).filter(|&l| s.keymaps[l] != d.keymaps[l]).count();
        if layer_n > 0 { lines.push(format!("Keymap modified on {layer_n} {}", if layer_n == 1 { "layer" } else { "layers" })); }
        if Self::libhmk_advanced_non_macro_dirty(s, d) { lines.push("Advanced keys modified".into()); }
        if Self::libhmk_macros_dirty(s, d) { lines.push("Macros modified".into()); }
        if s.gamepad_buttons != d.gamepad_buttons || s.gamepad_options != d.gamepad_options { lines.push("Gamepad bindings modified".into()); }
        if s.options.high_polling_rate_enabled != d.options.high_polling_rate_enabled {
            lines.push(format!("USB polling rate changed to {}", if d.options.high_polling_rate_enabled { "8000 Hz" } else { "1000 Hz" }));
        }
        if s.options.xinput_enabled != d.options.xinput_enabled {
            lines.push(format!("XInput gamepad mode {}", if d.options.xinput_enabled { "enabled" } else { "disabled" }));
        }
        if s.options.raw_extra != d.options.raw_extra { lines.push("Hardware options modified".into()); }
        lines
    }

    pub fn page_is_dirty(&self, page: Page) -> bool {
        if self.conn.usb_mode == UsbMode::CustomLibhmk {
            let (Some(s), Some(d)) = (&self.libhmk_stored, &self.libhmk) else { return false };
            let act_any_dirty = match (&s.actuation_hd, &d.actuation_hd) {
                (Some(sh), Some(dh)) => sh != dh,
                _ => s.actuation != d.actuation,
            };
            let act_pt_dirty = match (&s.actuation_hd, &d.actuation_hd) {
                (Some(sh), Some(dh)) => (0..NUM_KEYS).any(|k| sh[k].act_5um != dh[k].act_5um),
                _ => (0..NUM_KEYS).any(|k| s.actuation[k].actuation_point != d.actuation[k].actuation_point),
            };
            let rt_dirty = match (&s.actuation_hd, &d.actuation_hd) {
                (Some(sh), Some(dh)) => (0..NUM_KEYS).any(|k| {
                    let (a, b) = (sh[k], dh[k]);
                    a.rt_down_5um != b.rt_down_5um || a.rt_up_5um != b.rt_up_5um || a.continuous != b.continuous
                }),
                _ => (0..NUM_KEYS).any(|k| {
                    let (a, b) = (s.actuation[k], d.actuation[k]);
                    a.rt_down != b.rt_down || a.rt_up != b.rt_up || a.continuous != b.continuous
                }),
            };
            match page {
                Page::Quick => act_any_dirty || s.rgb.map(|r| r.tachyon_mode) != d.rgb.map(|r| r.tachyon_mode) || s.perf_config != d.perf_config,
                Page::Actuation => act_pt_dirty || s.perf_config != d.perf_config,
                Page::Rapid => rt_dirty,
                Page::Lighting => Self::libhmk_rgb_non_tachyon_dirty(s, d) || s.indicators != d.indicators,
                Page::Remap => s.keymaps != d.keymaps || s.gamepad_buttons != d.gamepad_buttons || s.gamepad_options != d.gamepad_options || Self::libhmk_macros_dirty(s, d),
                Page::Advanced => Self::libhmk_advanced_non_macro_dirty(s, d),
                Page::General => s.options != d.options,
                Page::Switch | Page::Backups | Page::Help => false,
            }
        } else {
            use draft::Area;
            let areas = self.drafts.dirty_areas();
            if areas.is_empty() { return false; }
            let has = |pred: fn(&Area) -> bool| areas.iter().any(pred);
            match page {
                Page::Quick => has(|a| matches!(a, Area::Actuation | Area::RapidTrigger | Area::Deadzone | Area::FalseTouch | Area::Competitive)),
                Page::Actuation => has(|a| matches!(a, Area::Actuation | Area::Deadzone | Area::FalseTouch | Area::Competitive)),
                Page::Rapid => has(|a| matches!(a, Area::RapidTrigger)),
                Page::Lighting => has(|a| matches!(a, Area::Lighting | Area::CustomColors)),
                Page::Remap => has(|a| matches!(a, Area::Keymap | Area::Macros)),
                Page::Advanced => has(|a| matches!(a, Area::Dks | Area::TapDance | Area::KeyPairs)),
                Page::Switch => has(|a| matches!(a, Area::SwitchType)),
                Page::General => has(|a| matches!(a, Area::Features)),
                Page::Backups | Page::Help => false,
            }
        }
    }

    pub fn libhmk_can_undo(&self) -> bool { !self.libhmk_undo.is_empty() }
    pub fn libhmk_can_redo(&self) -> bool { !self.libhmk_redo.is_empty() }

    fn push_libhmk_undo(&mut self, before: LibhmkStatus) {
        if self.libhmk_undo.len() >= 64 { self.libhmk_undo.remove(0); }
        self.libhmk_undo.push(before);
        self.libhmk_redo.clear();
    }

    fn swap_libhmk_draft(&mut self, mut next: LibhmkStatus) -> Option<LibhmkStatus> {
        if let Some(cur) = self.libhmk.as_mut() {
            next.key_cal = cur.key_cal;
            next.version = cur.version;
            next.health = cur.health.take();
            next.measured_scan_hz = cur.measured_scan_hz.take();
        }
        let prev = self.libhmk.replace(next);
        self.libhmk_sync_hsv_from_status();
        prev
    }

    pub fn libhmk_edit(&mut self, f: impl FnOnce(&mut LibhmkStatus)) {
        if self.busy() || self.calibrating() { return; }
        let Some(before) = self.libhmk.clone() else { return };
        if let Some(draft) = self.libhmk.as_mut() {
            f(draft);
            if !draft.settings_eq(&before) { self.push_libhmk_undo(before); }
        }
    }

    pub fn libhmk_undo(&mut self) {
        if self.busy() || self.calibrating() { return; }
        if let Some(prev) = self.libhmk_undo.pop() && let Some(cur) = self.swap_libhmk_draft(prev) {
            self.libhmk_redo.push(cur);
        }
    }

    pub fn libhmk_redo(&mut self) {
        if self.busy() || self.calibrating() { return; }
        if let Some(next) = self.libhmk_redo.pop() && let Some(cur) = self.swap_libhmk_draft(next) {
            self.libhmk_undo.push(cur);
        }
    }

    pub fn libhmk_revert(&mut self) {
        if self.busy() || self.calibrating() || !self.libhmk_is_dirty() { return; }
        if let Some(stored) = self.libhmk_stored.clone() && let Some(cur) = self.swap_libhmk_draft(stored) {
            self.push_libhmk_undo(cur);
        }
    }

    pub fn libhmk_dirty_keys(&self) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        let (Some(s), Some(d)) = (&self.libhmk_stored, &self.libhmk) else { return out };
        let layer = self.libhmk_layer.min(3);
        let mark = |out: &mut BTreeSet<usize>, k: usize| { if let Some(m) = led_to_matrix(k) { out.insert(m); } };
        match self.page {
            Page::Actuation => match (&s.actuation_hd, &d.actuation_hd) {
                (Some(sh), Some(dh)) => (0..NUM_KEYS).filter(|&k| sh[k].act_5um != dh[k].act_5um).for_each(|k| mark(&mut out, k)),
                _ => (0..NUM_KEYS).filter(|&k| s.actuation[k].actuation_point != d.actuation[k].actuation_point).for_each(|k| mark(&mut out, k)),
            },
            Page::Rapid => match (&s.actuation_hd, &d.actuation_hd) {
                (Some(sh), Some(dh)) => (0..NUM_KEYS).filter(|&k| {
                    let (a, b) = (sh[k], dh[k]);
                    a.rt_down_5um != b.rt_down_5um || a.rt_up_5um != b.rt_up_5um || a.continuous != b.continuous
                }).for_each(|k| mark(&mut out, k)),
                _ => (0..NUM_KEYS).filter(|&k| {
                    let (a, b) = (s.actuation[k], d.actuation[k]);
                    a.rt_down != b.rt_down || a.rt_up != b.rt_up || a.continuous != b.continuous
                }).for_each(|k| mark(&mut out, k)),
            },
            Page::Quick => match (&s.actuation_hd, &d.actuation_hd) {
                (Some(sh), Some(dh)) => (0..NUM_KEYS).filter(|&k| sh[k] != dh[k]).for_each(|k| mark(&mut out, k)),
                _ => (0..NUM_KEYS).filter(|&k| s.actuation[k] != d.actuation[k]).for_each(|k| mark(&mut out, k)),
            },
            Page::Lighting => (0..RGB_LED_COUNT).filter(|&k| s.per_key[k] != d.per_key[k]).for_each(|k| mark(&mut out, k)),
            Page::Remap => match self.libhmk_remap_subtab {
                1 => (0..NUM_KEYS).filter(|&k| s.gamepad_buttons[k] != d.gamepad_buttons[k]).for_each(|k| mark(&mut out, k)),
                2 => for idx in 0..NUM_ADVANCED_KEYS {
                    if s.advanced_keys[idx] != d.advanced_keys[idx] {
                        for ak in [s.advanced_keys[idx], d.advanced_keys[idx]] {
                            if ak.layer == layer && matches!(ak.data, AdvancedKeyData::Macro { .. }) { mark(&mut out, ak.key as usize); }
                        }
                    }
                },
                _ => (0..NUM_KEYS).filter(|&k| s.keymaps[layer as usize][k] != d.keymaps[layer as usize][k]).for_each(|k| mark(&mut out, k)),
            },
            Page::Advanced => for idx in 0..NUM_ADVANCED_KEYS {
                if s.advanced_keys[idx] != d.advanced_keys[idx] {
                    for ak in [s.advanced_keys[idx], d.advanced_keys[idx]] {
                        if ak.kind_id() != 0 && ak.layer == layer {
                            mark(&mut out, ak.key as usize);
                            if let AdvancedKeyData::NullBind { secondary_key, .. } = ak.data { mark(&mut out, secondary_key as usize); }
                        }
                    }
                }
            },
            _ => {}
        }
        out
    }

    fn spawn_libhmk_op(&mut self, op: LibhmkOp, cx: &mut Context<Self>, f: impl FnOnce(&mut LibhmkDevice) -> anyhow::Result<()> + Send + 'static) {
        if self.busy() || self.calibrating() { return; }
        self.libhmk_confirm_action = None;
        self.libhmk_op = Some(op);
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| {
            f(dev)?;
            dev.read_status()
        }));
        cx.notify();
    }

    pub fn libhmk_save(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        if !self.libhmk_is_dirty() { return; }
        let (Some(stored), Some(draft)) = (self.libhmk_stored.clone(), self.libhmk.clone()) else { return };
        let reboot_note = stored.options.xinput_enabled != draft.options.xinput_enabled
            || stored.options.high_polling_rate_enabled != draft.options.high_polling_rate_enabled;
        self.spawn_libhmk_op(LibhmkOp::Save { reboot_note }, cx, move |dev| {
            let _ = dev.apply_diff(&stored, &draft)?;
            Ok(())
        });
    }

    pub fn refresh_libhmk(&mut self) {
        if self.libhmk_task.is_some() || self.fw_task.is_some() { return; }
        self.libhmk_op = Some(LibhmkOp::Refresh);
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(|dev| dev.read_status()));
    }

    pub fn refresh_board_health(&mut self, cx: &mut Context<Self>) {
        if self.health_busy || self.busy() || self.calibrating() || self.conn.usb_mode != UsbMode::CustomLibhmk {
            return;
        }
        self.health_busy = true;
        self.health_task = Some(self.worker.spawn_libhmk_dev(|dev| dev.measure_health(200)));
        cx.notify();
    }

    pub fn libhmk_apply_preset(&mut self, preset_id: u8, cx: &mut Context<Self>) {
        let unlock = self.libhmk.as_ref().and_then(|s| s.rgb).is_some_and(|r| r.brightness_unlock);
        let Some((rgb_st, layers)) = madctl::libhmk::rgb_preset_config(preset_id, unlock) else { return };
        self.libhmk_edit(|st| { st.rgb = Some(rgb_st); st.layers = layers; });
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_update_rgb(&mut self, next: RgbGlobalState, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| st.rgb = Some(next));
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_update_layer(&mut self, idx: u8, layer: RgbLayer, cx: &mut Context<Self>) {
        let slot = (idx as usize).min(RGB_MAX_LAYERS - 1);
        self.libhmk_edit(|st| {
            st.layers[slot] = layer;
            if let Some(r) = st.rgb.as_mut() { r.preset_id = 0xFF; }
        });
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_update_indicators(&mut self, next: RgbIndicators, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| st.indicators = Some(next));
        self.libhmk_sync_hsv_from_status();
        cx.notify();
    }

    pub fn libhmk_paint_selected_keys(&mut self, color: RgbColor, cx: &mut Context<Self>) {
        if self.selected.is_empty() { return; }
        let sel = self.selected.clone();
        self.libhmk_edit(|st| {
            let mut changed = false;
            for (led_idx, pk) in LAYOUT.iter().enumerate().take(RGB_LED_COUNT) {
                if sel.contains(&proto::key_index(pk.row as usize, pk.col as usize)) {
                    st.per_key[led_idx] = color;
                    changed = true;
                }
            }
            if changed && let Some(r) = st.rgb.as_mut() { r.base_mode = 3; r.preset_id = 0xFF; }
        });
        cx.notify();
    }

    pub fn libhmk_fill_all_per_key(&mut self, color: RgbColor, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| {
            st.per_key = [color; RGB_LED_COUNT];
            if let Some(r) = st.rgb.as_mut() { r.base_mode = 3; r.preset_id = 0xFF; }
        });
        cx.notify();
    }

    pub fn libhmk_update_options(&mut self, next: LibhmkOptions, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| st.options = next);
        cx.notify();
    }

    pub fn libhmk_update_perf_config(&mut self, next: PerfConfig, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| st.perf_config = Some(next));
        cx.notify();
    }

    pub fn libhmk_key_switch_type(&self, led_idx: usize) -> u8 {
        self.libhmk_switch_types.get(led_idx).copied().unwrap_or(perf::MODEL_SWITCH_TYPE)
    }

    pub fn libhmk_key_travel(&self, led_idx: usize) -> f32 {
        madctl::switches::get(self.libhmk_key_switch_type(led_idx)).map_or(3.5, |s| s.travel_max)
    }

    pub fn libhmk_live_mm(&self, led_idx: usize, m_idx: usize) -> f32 {
        let hd_analog = self.libhmk.as_ref().is_some_and(|s| s.supports_actuation_hd());
        self.live
            .as_ref()
            .and_then(|l| l.get(m_idx))
            .map(|k| {
                if hd_analog {
                    k.depth
                } else {
                    madctl::libhmk::dist_to_mm_for(k.status, self.libhmk_key_travel(led_idx))
                }
            })
            .unwrap_or(0.0)
    }

    pub fn libhmk_flagged_keys(&self) -> BTreeSet<usize> {
        let mut out = self.libhmk_recal_needed.clone();
        if let Some(cal) = self.libhmk.as_ref().and_then(|s| s.key_cal.as_ref()) {
            for (led_idx, pk) in LAYOUT.iter().enumerate().take(NUM_KEYS) {
                if cal[led_idx].needs_calibration() {
                    out.insert(proto::key_index(pk.row as usize, pk.col as usize));
                }
            }
        }
        out
    }

    pub fn libhmk_set_switch_type(&mut self, switch_type: u8, cx: &mut Context<Self>) {
        if self.libhmk_cal.is_some() || self.busy() { return; }
        let safe_type = madctl::libhmk::sanitize_switch_type(switch_type);
        let mut changed = false;
        for led_idx in self.libhmk_target_keys() {
            if led_idx < NUM_KEYS && self.libhmk_switch_types[led_idx] != safe_type {
                self.libhmk_switch_types[led_idx] = safe_type;
                if let Some(m) = led_to_matrix(led_idx) { self.libhmk_recal_needed.insert(m); }
                changed = true;
            }
        }
        if changed {
            save_libhmk_switch_types(&self.libhmk_switch_types);
            if self.libhmk_stored.as_ref().is_some_and(|s| s.switch_types.is_some()) {
                let sw = self.libhmk_switch_types;
                if let Some(s) = self.libhmk_stored.as_mut() { s.switch_types = Some(sw); }
                if let Some(d) = self.libhmk.as_mut() { d.switch_types = Some(sw); }
                self.libhmk_sw_task = Some(self.worker.spawn_libhmk_dev(move |dev| dev.set_switch_types(&sw)));
            }
        }
        cx.notify();
    }

    pub fn libhmk_start_calibration(&mut self, cx: &mut Context<Self>) {
        let targets = if self.selected.is_empty() { all_keys() } else { self.selected.clone() };
        self.libhmk_start_calibration_for(targets, cx);
    }

    pub fn libhmk_start_calibration_for(&mut self, targets: BTreeSet<usize>, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() || targets.is_empty() { return; }
        let full_board = targets.len() == all_keys().len();
        let hmk_keys: Vec<u8> = LAYOUT.iter().enumerate().take(NUM_KEYS)
            .filter_map(|(li, pk)| targets.contains(&proto::key_index(pk.row as usize, pk.col as usize)).then_some(li as u8))
            .collect();
        self.libhmk_confirm_action = None;
        self.libhmk_cal = Some((targets, BTreeSet::new()));
        self.sync_live();
        if full_board {
            self.libhmk_op = Some(LibhmkOp::CalStart);
            self.libhmk_task = Some(self.worker.spawn_libhmk_dev(|dev| { dev.recalibrate()?; dev.read_status() }));
        } else if !hmk_keys.is_empty() {
            self.libhmk_op = Some(LibhmkOp::CalStart);
            self.libhmk_task = Some(self.worker.spawn_libhmk_dev(move |dev| { let _ = dev.reset_key_calibration(&hmk_keys)?; dev.read_status() }));
        }
        cx.notify();
    }

    pub fn libhmk_finish_calibration(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.libhmk_cal.is_none() { return; }
        self.libhmk_confirm_action = None;
        self.libhmk_op = Some(LibhmkOp::CalFinish);
        self.libhmk_task = Some(self.worker.spawn_libhmk_dev(|dev| { dev.save_calibration_threshold()?; dev.read_status() }));
        cx.notify();
    }

    pub fn libhmk_cancel_calibration(&mut self, cx: &mut Context<Self>) {
        if self.busy() { return; }
        self.libhmk_cal = None;
        self.libhmk_confirm_action = None;
        self.sync_live();
        self.refresh_libhmk();
        self.toast(false, "Calibration cancelled", vec!["Temporary calibration baselines were reset for those keys. Replug or calibrate again when ready.".into()], cx);
        cx.notify();
    }

    pub fn libhmk_reboot(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() { return; }
        self.libhmk_op = Some(LibhmkOp::Reboot);
        self.libhmk_task = Some(self.worker.spawn_raw(|_, _| {
            LibhmkDevice::open()?.reboot()?;
            std::thread::sleep(Duration::from_millis(1800));
            LibhmkDevice::open()?.read_status()
        }));
        self.toast(false, "Rebooting keyboard…", vec!["USB will re-enumerate with your new polling-rate / XInput settings.".into()], cx);
        cx.notify();
    }

    pub fn selected_libhmk_keys(&self) -> Vec<u8> {
        LAYOUT.iter().enumerate().take(NUM_KEYS)
            .filter_map(|(li, pk)| self.selected.contains(&proto::key_index(pk.row as usize, pk.col as usize)).then_some(li as u8))
            .collect()
    }

    fn reset_libhmk_profile_ui(&mut self) {
        self.libhmk_layer = 0;
        self.libhmk_extra_layers = [true, false, false, false];
        self.libhmk_macro_draft.clear();
        self.libhmk_rt_split = false;
        self.libhmk_adv_editing = false;
        self.libhmk_adv_edit_slot = None;
        self.libhmk_socd_swap = false;
        self.clear_text_edits();
        self.libhmk_confirm_action = None;
        self.profile_menu_open = false;
        self.libhmk_undo.clear();
        self.libhmk_redo.clear();
        self.libhmk_drag_base = None;
        self.libhmk_clear_drag();
    }

    pub fn libhmk_switch_profile(&mut self, profile: u8, cx: &mut Context<Self>) {
        self.spawn_libhmk_op(LibhmkOp::SwitchProfile, cx, move |dev| dev.set_profile(profile));
    }

    pub fn libhmk_reset_profile(&mut self, profile: u8, cx: &mut Context<Self>) {
        self.spawn_libhmk_op(LibhmkOp::ResetProfile(profile), cx, move |dev| dev.reset_profile(profile));
    }

    pub fn libhmk_duplicate_profile(&mut self, dst: u8, src: u8, cx: &mut Context<Self>) {
        self.spawn_libhmk_op(LibhmkOp::DuplicateProfile { src, dst }, cx, move |dev| dev.duplicate_profile(dst, src));
    }

    pub fn libhmk_set_keymap_layer(&mut self, _profile: u8, layer: u8, keys: [u8; NUM_KEYS], cx: &mut Context<Self>) {
        let l = (layer as usize).min(NUM_LAYERS - 1);
        let prev = self.libhmk_stored.as_ref().map(|s| s.keymaps[l]);
        if let Err(e) = madctl::libhmk::validate_keymap_sp_boot(prev.as_ref(), &keys) {
            self.toast(true, "Blocked keycode", vec![format!("{e:#}")], cx);
            return;
        }
        self.libhmk_edit(|st| st.keymaps[l] = keys);
        cx.notify();
    }

    pub fn libhmk_set_actuation(
        &mut self,
        _profile: u8,
        map: [Actuation; NUM_KEYS],
        hd_map: Option<[ActuationHd; NUM_KEYS]>,
        cx: &mut Context<Self>,
    ) {
        self.libhmk_edit(|st| {
            st.actuation = map;
            if let Some(hd) = hd_map {
                st.actuation_hd = Some(hd);
            }
        });
        cx.notify();
    }

    pub fn libhmk_set_advanced_key(&mut self, _profile: u8, slot: u8, ak: AdvancedKey, cx: &mut Context<Self>) {
        let s = slot as usize;
        if s >= NUM_ADVANCED_KEYS { return; }
        self.libhmk_edit(|st| {
            if let AdvancedKeyData::Macro { head } = st.advanced_keys[s].data { libhmk_ui::free_macro_chain(&mut st.macros, head); }
            st.advanced_keys[s] = ak;
        });
        cx.notify();
    }

    pub fn libhmk_save_advanced_key_clean(&mut self, ak: AdvancedKey, cx: &mut Context<Self>) -> bool {
        if self.busy() || self.calibrating() { return false; }
        let Some(cur) = self.libhmk.as_ref() else { return false };
        let k2 = match ak.data { AdvancedKeyData::NullBind { secondary_key, .. } => Some(secondary_key), _ => None };
        let mut conflicting: Vec<usize> = cur.advanced_keys.iter().enumerate()
            .filter_map(|(i, a)| (a.kind_id() != 0 && a.layer == ak.layer && (adv_hits_key(a, ak.key) || k2.is_some_and(|b| adv_hits_key(a, b)))).then_some(i))
            .collect();
        if let Some(es) = self.libhmk_adv_edit_slot && es < NUM_ADVANCED_KEYS && !conflicting.contains(&es) {
            conflicting.insert(0, es);
        }
        let Some(slot_idx) = conflicting.first().copied().or_else(|| cur.advanced_keys.iter().position(|a| a.kind_id() == 0)) else {
            self.toast(true, "All 32 slots are full", vec!["Delete an unused binding first.".into()], cx);
            return false;
        };
        self.libhmk_adv_edit_slot = None;
        self.libhmk_edit(|st| {
            for &ci in &conflicting {
                if let AdvancedKeyData::Macro { head } = st.advanced_keys[ci].data { libhmk_ui::free_macro_chain(&mut st.macros, head); }
                st.advanced_keys[ci] = AdvancedKey::default();
            }
            st.advanced_keys[slot_idx] = ak;
        });
        cx.notify();
        true
    }

    pub fn libhmk_bind_macro_draft(&mut self, layer: u8, key: u8, cx: &mut Context<Self>) -> bool {
        if self.busy() || self.calibrating() || self.libhmk_macro_draft.is_empty() { return false; }
        let Some(cur) = self.libhmk.as_ref() else { return false };
        let conflicting: Vec<usize> = cur.advanced_keys.iter().enumerate()
            .filter_map(|(i, a)| (a.kind_id() != 0 && a.layer == layer && adv_hits_key(a, key)).then_some(i))
            .collect();
        let Some(slot_idx) = conflicting.first().copied().or_else(|| cur.advanced_keys.iter().position(|a| a.kind_id() == 0)) else {
            self.toast(true, "All 32 slots are full", vec!["Delete an unused binding first.".into()], cx);
            return false;
        };
        let mut nodes = cur.macros;
        for &ci in &conflicting {
            if let AdvancedKeyData::Macro { head } = cur.advanced_keys[ci].data { libhmk_ui::free_macro_chain(&mut nodes, head); }
        }
        let free: Vec<usize> = nodes.iter().enumerate().filter_map(|(i, n)| (n.action == 0).then_some(i)).collect();
        if free.len() < self.libhmk_macro_draft.len() {
            self.toast(true, "Not enough macro space", vec![], cx);
            return false;
        }
        let head = free[0] as u8;
        for (idx, &(keycode, action, delay)) in self.libhmk_macro_draft.iter().enumerate() {
            let next = if idx + 1 < self.libhmk_macro_draft.len() { free[idx + 1] as u8 } else { madctl::libhmk::MACRO_NODE_NONE };
            nodes[free[idx]] = MacroNode { keycode, action, delay, next };
        }
        let ak = AdvancedKey { layer, key, data: AdvancedKeyData::Macro { head } };
        self.libhmk_macro_draft.clear();
        self.libhmk_edit(|st| {
            for &ci in &conflicting { st.advanced_keys[ci] = AdvancedKey::default(); }
            st.macros = nodes;
            st.advanced_keys[slot_idx] = ak;
        });
        cx.notify();
        true
    }

    pub fn libhmk_delete_macro_slot(&mut self, slot: u8, cx: &mut Context<Self>) {
        self.libhmk_set_advanced_key(0, slot, AdvancedKey::default(), cx);
    }

    pub fn libhmk_set_gamepad_buttons(&mut self, _profile: u8, btns: [u8; NUM_KEYS], cx: &mut Context<Self>) {
        self.libhmk_edit(|st| st.gamepad_buttons = btns);
        cx.notify();
    }

    pub fn libhmk_set_gamepad_options(&mut self, _profile: u8, opts: GamepadOptions, cx: &mut Context<Self>) {
        self.libhmk_edit(|st| st.gamepad_options = opts);
        cx.notify();
    }

    // ---- Custom libhmk sliders, number boxes & 2D SV/Hue colour picker ----

    pub fn libhmk_has_selection(&self) -> bool { !self.selected.is_empty() }
    pub fn libhmk_target_keys(&self) -> Vec<usize> { self.selected_libhmk_keys().into_iter().map(|k| k as usize).collect() }

    pub fn libhmk_range(&self, f: LibhmkField) -> (f32, f32, f32) {
        let hd = self.libhmk.as_ref().is_some_and(|s| s.supports_actuation_hd());
        match f {
            LibhmkField::Actuation => {
                let targets = self.libhmk_target_keys();
                let min_t = if targets.is_empty() { 3.5 } else { targets.into_iter().map(|k| self.libhmk_key_travel(k)).fold(4.0f32, f32::min) };
                (0.10, (min_t - 0.05).max(0.20), 0.01)
            }
            LibhmkField::RtDown | LibhmkField::RtUp => (if hd { 0.01 } else { 0.05 }, 2.00, 0.01),
            LibhmkField::RgbBrightness => (0.0, if self.libhmk.as_ref().and_then(|s| s.rgb).is_some_and(|r| r.brightness_unlock) { 100.0 } else { 70.0 }, 1.0),
            LibhmkField::LayerOpacity | LibhmkField::LayerSpeed => (0.0, 100.0, 1.0),
            LibhmkField::LayerWidth => (1.0, 100.0, 1.0),
            LibhmkField::TapTerm => (80.0, 500.0, 10.0),
            LibhmkField::DksBottomOut => {
                let max_t = self.selected_libhmk_keys().first().map(|&k| self.libhmk_key_travel(k as usize)).unwrap_or(3.5);
                (1.50, (max_t - 0.15).max(1.60), 0.10)
            }
        }
    }

    pub fn libhmk_rt_is_split(&self) -> bool {
        self.libhmk_rt_split || self.libhmk.as_ref().is_some_and(|st| {
            self.libhmk_target_keys().iter().any(|&k| st.key_rt_is_split(k))
        })
    }

    pub fn libhmk_field_val(&self, f: LibhmkField) -> Val {
        match f {
            LibhmkField::TapTerm => return Val::Same(self.libhmk_tap_term as f32),
            LibhmkField::DksBottomOut => return Val::Same(self.libhmk_dks_bottom_mm),
            _ => {}
        }
        let Some(st) = self.libhmk.as_ref() else { return Val::None };
        let l = st.layers[self.libhmk_rgb_layer.min(RGB_MAX_LAYERS - 1)];
        match f {
            LibhmkField::Actuation => {
                let t = self.libhmk_target_keys();
                if t.is_empty() { return Val::None; }
                fold_mm_val(t.into_iter().map(|k| st.key_actuation_mm(k, self.libhmk_key_travel(k))), Val::None)
            }
            LibhmkField::RtDown => {
                let t = self.libhmk_target_keys();
                if t.is_empty() { return Val::None; }
                fold_mm_val(t.into_iter().filter_map(|k| st.key_rt_down_mm(k, self.libhmk_key_travel(k))), Val::Same(0.10))
            }
            LibhmkField::RtUp => {
                let t = self.libhmk_target_keys();
                if t.is_empty() { return Val::None; }
                fold_mm_val(t.into_iter().filter_map(|k| st.key_rt_up_mm(k, self.libhmk_key_travel(k))), Val::Same(0.10))
            }
            LibhmkField::RgbBrightness => st.rgb.map_or(Val::None, |r| {
                let cap = if r.brightness_unlock { 255u8 } else { madctl::libhmk::RGB_SOFT_CAP };
                Val::Same(((r.brightness.min(cap) as f32 / 255.0) * 100.0).round())
            }),
            LibhmkField::LayerOpacity => Val::Same(((l.opacity as f32 / 255.0) * 100.0).round()),
            LibhmkField::LayerSpeed => Val::Same(((l.speed as f32 / 255.0) * 100.0).round()),
            LibhmkField::LayerWidth => Val::Same(((l.width.max(1) as f32 / 255.0) * 100.0).round().max(1.0)),
            LibhmkField::TapTerm | LibhmkField::DksBottomOut => unreachable!(),
        }
    }

    pub fn libhmk_field_value(&self, f: LibhmkField) -> Option<f32> { self.libhmk_field_val(f).thumb() }

    pub fn libhmk_set_field_local(&mut self, f: LibhmkField, raw_v: f32) -> bool {
        let (lo, hi, _) = self.libhmk_range(f);
        let v = raw_v.clamp(lo, hi);
        match f {
            LibhmkField::TapTerm => { self.libhmk_tap_term = ((v / 10.0).round() * 10.0).clamp(lo, hi) as u16; return false; }
            LibhmkField::DksBottomOut => { self.libhmk_dks_bottom_mm = ((v * 20.0).round() / 20.0).clamp(lo, hi); return false; }
            _ => {}
        }
        let targets = self.libhmk_target_keys();
        if f.needs_selection() && targets.is_empty() { return false; }
        let split = self.libhmk_rt_is_split();
        let slot = self.libhmk_rgb_layer.min(RGB_MAX_LAYERS - 1);
        let travels: Vec<f32> = targets.iter().map(|&k| self.libhmk_key_travel(k)).collect();
        let Some(st) = self.libhmk.as_mut() else { return false };
        let pct_u8 = |min_v: f32, max_v: f32| ((v / 100.0) * 255.0).round().clamp(min_v, max_v) as u8;
        match f {
            LibhmkField::Actuation => {
                let snapped = ((v * 100.0).round() / 100.0).clamp(lo, hi);
                let u5 = ActuationHd::mm_to_5um(snapped).clamp(madctl::libhmk::ACT2_MIN_ACT_UNITS, madctl::libhmk::ACT2_MAX_UNITS);
                for (&k, &t_mm) in targets.iter().zip(travels.iter()) {
                    if let Some(hd) = st.actuation_hd.as_mut() {
                        hd[k].act_5um = u5.min(ActuationHd::mm_to_5um(t_mm));
                        st.actuation[k] = hd[k].to_legacy(t_mm);
                    } else {
                        st.actuation[k].actuation_point = madctl::libhmk::mm_to_dist_for(snapped, t_mm).clamp(4, 254);
                    }
                }
                true
            }
            LibhmkField::RtDown => {
                let snapped = ((v * 100.0).round() / 100.0).clamp(lo, hi);
                let u5 = ActuationHd::mm_to_5um(snapped).clamp(1, madctl::libhmk::ACT2_MAX_UNITS);
                let mut touched = false;
                for (&k, &t_mm) in targets.iter().zip(travels.iter()) {
                    if let Some(hd) = st.actuation_hd.as_mut() {
                        if hd[k].rt_down_5um > 0 {
                            hd[k].rt_down_5um = u5;
                            if !split || hd[k].rt_up_5um == 0 { hd[k].rt_up_5um = u5; }
                            st.actuation[k] = hd[k].to_legacy(t_mm);
                            touched = true;
                        }
                    } else if st.actuation[k].rt_down > 0 {
                        let dist = madctl::libhmk::mm_to_dist_for(snapped, t_mm).max(3);
                        st.actuation[k].rt_down = dist;
                        if !split || st.actuation[k].rt_up == 0 { st.actuation[k].rt_up = dist; }
                        touched = true;
                    }
                }
                touched
            }
            LibhmkField::RtUp => {
                let snapped = ((v * 100.0).round() / 100.0).clamp(lo, hi);
                let u5 = ActuationHd::mm_to_5um(snapped).clamp(1, madctl::libhmk::ACT2_MAX_UNITS);
                let mut touched = false;
                for (&k, &t_mm) in targets.iter().zip(travels.iter()) {
                    if let Some(hd) = st.actuation_hd.as_mut() {
                        if hd[k].rt_down_5um > 0 {
                            hd[k].rt_up_5um = u5;
                            st.actuation[k] = hd[k].to_legacy(t_mm);
                            touched = true;
                        }
                    } else if st.actuation[k].rt_down > 0 {
                        st.actuation[k].rt_up = madctl::libhmk::mm_to_dist_for(snapped, t_mm).max(3);
                        touched = true;
                    }
                }
                touched
            }
            LibhmkField::RgbBrightness => {
                let Some(r) = st.rgb.as_mut() else { return false };
                let cap = if r.brightness_unlock { 255.0 } else { madctl::libhmk::RGB_SOFT_CAP as f32 };
                r.brightness = pct_u8(0.0, cap);
                true
            }
            LibhmkField::LayerOpacity => {
                st.layers[slot].opacity = pct_u8(0.0, 255.0);
                if let Some(r) = st.rgb.as_mut() { r.preset_id = 0xFF; }
                true
            }
            LibhmkField::LayerSpeed => {
                st.layers[slot].speed = pct_u8(0.0, 255.0);
                if let Some(r) = st.rgb.as_mut() { r.preset_id = 0xFF; }
                true
            }
            LibhmkField::LayerWidth => {
                st.layers[slot].width = pct_u8(1.0, 255.0);
                if let Some(r) = st.rgb.as_mut() { r.preset_id = 0xFF; }
                true
            }
            LibhmkField::TapTerm | LibhmkField::DksBottomOut => false,
        }
    }

    pub fn libhmk_step_field(&mut self, f: LibhmkField, dir: f32, _cx: &mut Context<Self>) {
        if !f.is_editor() && (self.busy() || self.calibrating()) { return; }
        let (lo, hi, step) = self.libhmk_range(f);
        let before = self.libhmk.clone();
        let Some(cur) = self.libhmk_field_value(f) else { return };
        let is_mm = f.needs_selection();
        let target = if is_mm && step > 0.0 {
            let next = if dir > 0.0 { (((cur + 1e-4) / step).floor() + 1.0) * step } else { (((cur - 1e-4) / step).ceil() - 1.0) * step };
            ((next * 100.0).round() / 100.0).clamp(lo, hi)
        } else {
            cur + dir * step
        };
        let mut changed = self.libhmk_set_field_local(f, target);
        if is_mm && ((dir > 0.0 && cur < hi - 1e-4) || (dir < 0.0 && cur > lo + 1e-4))
            && let (Some(prev), Some(now)) = (before.as_ref(), self.libhmk.as_ref())
            && now.settings_eq(prev)
        {
            let targets = self.libhmk_target_keys();
            let split = self.libhmk_rt_is_split();
            if !targets.is_empty() && let Some(st) = self.libhmk.as_mut() && st.actuation_hd.is_none() {
                let bump = |old: u8, lo_b: u8, hi_b: u8| if dir > 0.0 { old.saturating_add(1).min(hi_b) } else { old.saturating_sub(1).max(lo_b) };
                for &k in &targets {
                    match f {
                        LibhmkField::Actuation => { st.actuation[k].actuation_point = bump(st.actuation[k].actuation_point, 4, 254); changed = true; }
                        LibhmkField::RtDown if st.actuation[k].rt_down > 0 => {
                            let d = bump(st.actuation[k].rt_down, 3, 255);
                            st.actuation[k].rt_down = d;
                            if !split || st.actuation[k].rt_up == 0 { st.actuation[k].rt_up = d; }
                            changed = true;
                        }
                        LibhmkField::RtUp if st.actuation[k].rt_down > 0 => {
                            let cur_up = if st.actuation[k].rt_up > 0 { st.actuation[k].rt_up } else { st.actuation[k].rt_down };
                            st.actuation[k].rt_up = bump(cur_up, 3, 255);
                            changed = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        if changed && let (Some(prev), Some(now)) = (before, self.libhmk.as_ref()) && !now.settings_eq(&prev) {
            self.push_libhmk_undo(prev);
        }
    }

    pub fn libhmk_start_slider(&mut self, f: LibhmkField, vertical: bool, pos: gpui::Point<Pixels>) {
        if (!f.is_editor() && (self.busy() || self.calibrating())) || (f.needs_selection() && !self.libhmk_has_selection()) { return; }
        self.clear_text_edits();
        if !f.is_editor() { self.libhmk_drag_base = self.libhmk.clone(); }
        self.libhmk_slider = Some((f, vertical));
        self.libhmk_slider_from_mouse(pos);
    }

    pub fn libhmk_slider_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some((f, vertical)) = self.libhmk_slider else { return };
        let Some(b) = self.libhmk_slider_bounds.borrow().get(&f).copied() else { return };
        let (lo, hi, step) = self.libhmk_range(f);
        let raw = lo + drag_frac(pos, b, vertical) * (hi - lo);
        let snapped = if f.is_int() { (raw / step).round() * step } else { (raw * 100.0).round() / 100.0 };
        let _ = self.libhmk_set_field_local(f, snapped);
    }

    pub fn libhmk_start_num_editing(&mut self, f: LibhmkField) {
        if (!f.is_editor() && (self.busy() || self.calibrating())) || (f.needs_selection() && !self.libhmk_has_selection()) { return; }
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        let text = self.libhmk_field_val(f).get().map(|v| if f.is_int() { format!("{v:.0}") } else { format!("{v:.2}") }).unwrap_or_default();
        self.libhmk_num_editing = Some((f, text));
    }

    fn commit_libhmk_num_editing(&mut self, _cx: &mut Context<Self>) {
        let before = self.libhmk.clone();
        if let Some((f, text)) = self.libhmk_num_editing.take()
            && (f.is_editor() || (!self.busy() && !self.calibrating()))
            && let Ok(v) = text.replace(',', ".").trim().parse::<f32>()
            && self.libhmk_set_field_local(f, v)
            && let (Some(prev), Some(now)) = (before, self.libhmk.as_ref())
            && !now.settings_eq(&prev)
        {
            self.push_libhmk_undo(prev);
        }
    }

    pub fn libhmk_active_color(&self) -> RgbColor {
        let Some(st) = &self.libhmk else { return self.libhmk_paint_color };
        let layer = st.layers[self.libhmk_rgb_layer.min(RGB_MAX_LAYERS - 1)];
        let ind = st.indicators.unwrap_or_default();
        match self.libhmk_color_slot {
            LibhmkColorSlot::BaseA => st.rgb.map(|r| r.base_color_a).unwrap_or(self.libhmk_paint_color),
            LibhmkColorSlot::BaseB => st.rgb.map(|r| r.base_color_b).unwrap_or(self.libhmk_paint_color),
            LibhmkColorSlot::PaintBrush => self.libhmk_paint_color,
            LibhmkColorSlot::LayerA => layer.color_a,
            LibhmkColorSlot::LayerB => layer.color_b,
            LibhmkColorSlot::IndCaps => ind.caps_color,
            LibhmkColorSlot::IndFn(i) => ind.fn_layer_colors[(i as usize).min(2)],
            LibhmkColorSlot::IndGroupNav => ind.group_nav_color,
            LibhmkColorSlot::IndGroupFkey => ind.group_fkey_color,
            LibhmkColorSlot::IndGroupMedia => ind.group_media_color,
            LibhmkColorSlot::IndGroupSys => ind.group_sys_color,
        }
    }

    pub fn libhmk_sync_hsv_from_status(&mut self) {
        let c = self.libhmk_active_color();
        let (h, s, v) = rgb_to_hsv(Rgb::new(c.r, c.g, c.b));
        self.libhmk_hsv = if s < 1e-4 || v < 1e-4 { (self.libhmk_hsv.0, s, v) } else { (h, s, v) };
    }

    /// Pick the default Fn layer (1..=3) for live indicator preview (first layer with bindings, else Fn 1).
    pub fn libhmk_default_preview_fn(&self) -> u8 {
        if let IndicatorPreview::Fn(l) = self.libhmk_ind_preview {
            return l.clamp(1, 3);
        }
        if let Some(st) = &self.libhmk {
            for (l, layer) in st.keymaps.iter().enumerate().skip(1) {
                if layer.iter().any(|&c| c != 0x00 && c != 0x01 && c != 0xD4) {
                    return l as u8;
                }
            }
        }
        1
    }

    pub fn libhmk_select_color_slot(&mut self, slot: LibhmkColorSlot) {
        self.libhmk_color_slot = slot;
        self.libhmk_hex_editing = None;
        self.libhmk_rgb_editing = None;
        match slot {
            LibhmkColorSlot::IndCaps => self.libhmk_ind_preview = IndicatorPreview::Caps,
            LibhmkColorSlot::IndFn(i) => self.libhmk_ind_preview = IndicatorPreview::Fn(i.min(2) + 1),
            LibhmkColorSlot::IndGroupNav | LibhmkColorSlot::IndGroupFkey | LibhmkColorSlot::IndGroupMedia | LibhmkColorSlot::IndGroupSys => {
                self.libhmk_ind_preview = IndicatorPreview::Fn(self.libhmk_default_preview_fn());
            }
            _ => {}
        }
        self.libhmk_sync_hsv_from_status();
    }

    pub fn libhmk_set_active_color_local(&mut self, c: RgbColor, sync_hsv: bool) -> bool {
        if sync_hsv {
            self.libhmk_hsv = rgb_to_hsv(Rgb::new(c.r, c.g, c.b));
        }
        let slot = self.libhmk_color_slot;
        let layer_idx = self.libhmk_rgb_layer.min(RGB_MAX_LAYERS - 1);
        match slot {
            LibhmkColorSlot::PaintBrush => {
                self.libhmk_paint_color = c;
                if !self.selected.is_empty() && let Some(st) = self.libhmk.as_mut() {
                    for (led_idx, pk) in LAYOUT.iter().enumerate().take(RGB_LED_COUNT) {
                        if self.selected.contains(&proto::key_index(pk.row as usize, pk.col as usize)) {
                            st.per_key[led_idx] = c;
                        }
                    }
                    if let Some(r) = st.rgb.as_mut() { r.base_mode = 3; r.preset_id = 0xFF; }
                    return true;
                }
                false
            }
            LibhmkColorSlot::BaseA => {
                let Some(r) = self.libhmk.as_mut().and_then(|st| st.rgb.as_mut()) else { return false };
                r.base_color_a = c;
                if r.base_mode == 1 { r.base_color_b = c; }
                r.preset_id = 0xFF;
                true
            }
            LibhmkColorSlot::BaseB => {
                let Some(r) = self.libhmk.as_mut().and_then(|st| st.rgb.as_mut()) else { return false };
                r.base_color_b = c;
                r.preset_id = 0xFF;
                true
            }
            LibhmkColorSlot::LayerA | LibhmkColorSlot::LayerB => {
                let Some(st) = self.libhmk.as_mut() else { return false };
                if slot == LibhmkColorSlot::LayerA { st.layers[layer_idx].color_a = c; } else { st.layers[layer_idx].color_b = c; }
                if let Some(r) = st.rgb.as_mut() { r.preset_id = 0xFF; }
                true
            }
            LibhmkColorSlot::IndCaps
            | LibhmkColorSlot::IndFn(_)
            | LibhmkColorSlot::IndGroupNav
            | LibhmkColorSlot::IndGroupFkey
            | LibhmkColorSlot::IndGroupMedia
            | LibhmkColorSlot::IndGroupSys => {
                let Some(ind) = self.libhmk.as_mut().and_then(|st| st.indicators.as_mut()) else { return false };
                match slot {
                    LibhmkColorSlot::IndCaps => ind.caps_color = c,
                    LibhmkColorSlot::IndFn(i) => ind.fn_layer_colors[(i as usize).min(2)] = c,
                    LibhmkColorSlot::IndGroupNav => ind.group_nav_color = c,
                    LibhmkColorSlot::IndGroupFkey => ind.group_fkey_color = c,
                    LibhmkColorSlot::IndGroupMedia => ind.group_media_color = c,
                    LibhmkColorSlot::IndGroupSys => ind.group_sys_color = c,
                    _ => unreachable!(),
                }
                true
            }
        }
    }

    pub fn libhmk_pick_swatch(&mut self, c: RgbColor, _cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() { return; }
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
        if self.busy() || self.calibrating() { return; }
        self.clear_text_edits();
        self.libhmk_drag_base = self.libhmk.clone();
        self.libhmk_color_drag = Some(part);
        self.libhmk_color_from_mouse(pos);
    }

    pub fn libhmk_color_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some(part) = self.libhmk_color_drag else { return };
        let Some(b) = self.libhmk_color_bounds.borrow().get(&part).copied() else { return };
        self.libhmk_hsv = hsv_from_drag(part, pos, b, self.libhmk_hsv);
        let rgb_val = hsv_to_rgb(self.libhmk_hsv.0, self.libhmk_hsv.1, self.libhmk_hsv.2);
        let _ = self.libhmk_set_active_color_local(RgbColor::new(rgb_val.r, rgb_val.g, rgb_val.b), false);
    }

    pub fn libhmk_pick_eyedropper(&mut self) {
        let Some(st) = &self.libhmk else { return };
        if let Some(&k) = self.selected_libhmk_keys().first() && (k as usize) < RGB_LED_COUNT {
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
        if let Some(text) = self.libhmk_hex_editing.take() && let Ok(c) = text.parse::<Rgb>() {
            self.libhmk_pick_swatch(RgbColor::new(c.r, c.g, c.b), cx);
        }
    }

    pub fn libhmk_start_rgb_editing(&mut self, chan: u8) {
        self.libhmk_num_editing = None;
        self.libhmk_hex_editing = None;
        let c = self.libhmk_active_color();
        let val = match chan { 0 => c.r, 1 => c.g, _ => c.b };
        self.libhmk_rgb_editing = Some((chan, val.to_string()));
    }

    fn commit_libhmk_rgb_editing(&mut self, cx: &mut Context<Self>) {
        if let Some((chan, text)) = self.libhmk_rgb_editing.take() && let Ok(val) = text.trim().parse::<u16>() {
            let v = val.min(255) as u8;
            let mut c = self.libhmk_active_color();
            match chan { 0 => c.r = v, 1 => c.g = v, _ => c.b = v }
            self.libhmk_pick_swatch(c, cx);
        }
    }

    // ------------------------------------------------------------ Firmware Switcher

    pub fn import_stock_firmware(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() { return; }
        let Some(src) = pick_firmware_bin_file("Select official MAD60 HE V2 Stock firmware (.bin)") else { return };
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
            Err(e) => self.toast(true, "Invalid Stock firmware image", vec![format!("{e:#}")], cx),
        }
    }

    pub fn import_custom_firmware(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() || self.update_dl_busy { return; }
        let Some(src) = pick_firmware_bin_file("Select LeiifaMLv2 custom firmware (.bin)") else { return };
        match FirmwareSlot::CustomLibhmk.import_verified(&src) {
            Ok((dst, parsed)) => {
                self.refresh_fw_slot_paths();
                self.toast(
                    false,
                    format!("Loaded LeiifaMLv2 v{}", parsed.version_string()),
                    vec![
                        format!("Verified {} pages with built-in crash recovery.", parsed.page_count()),
                        format!("Saved locally at {}.", dst.display()),
                    ],
                    cx,
                );
                cx.notify();
            }
            Err(e) => self.toast(true, "Invalid LeiifaMLv2 firmware image", vec![format!("{e:#}")], cx),
        }
    }

    pub fn check_github_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_check_busy || self.update_dl_busy { return; }
        self.update_check_busy = true;
        cx.notify();
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let res = iap::check_latest_github_release().map_err(|e| format!("{e:#}"));
            let _ = tx.send(res);
        });
        cx.spawn(async move |this, cx| {
            let res = match rx.await {
                Ok(r) => r,
                Err(_) => Err("Update check was interrupted.".into()),
            };
            let _ = this.update(cx, |s, cx| {
                s.update_check_busy = false;
                match &res {
                    Ok(rel) => {
                        let local_ver = s.fw_custom_best.as_ref()
                            .map(|c| iap::bcd_version_key(c.parsed.ver_major, c.parsed.ver_minor));
                        let has_newer = matches!((rel.release_version, local_ver), (Some(rv), Some(lv)) if rv > lv)
                            || (rel.release_version.is_some() && local_ver.is_none());
                        if has_newer {
                            s.toast(
                                false,
                                format!("New release {} available on GitHub", rel.tag),
                                vec!["Click Download & Verify .bin in General Settings → Firmware.".into()],
                                cx,
                            );
                        } else {
                            s.toast(
                                false,
                                format!("Up to date ({})", rel.tag),
                                vec!["You already have the latest LeiifaMLv2 firmware.".into()],
                                cx,
                            );
                        }
                    }
                    Err(e) => s.toast(true, "Could not check GitHub for updates", vec![e.clone()], cx),
                }
                s.update_status = Some(res);
                cx.notify();
            });
        }).detach();
    }

    pub fn download_github_firmware(&mut self, url: String, cx: &mut Context<Self>) {
        if self.update_dl_busy || self.busy() || self.calibrating() { return; }
        self.update_dl_busy = true;
        cx.notify();
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let res = iap::download_and_import_custom_firmware(&url).map_err(|e| format!("{e:#}"));
            let _ = tx.send(res);
        });
        cx.spawn(async move |this, cx| {
            let res = match rx.await {
                Ok(r) => r,
                Err(_) => Err("Firmware download was interrupted.".into()),
            };
            let _ = this.update(cx, |s, cx| {
                s.update_dl_busy = false;
                match res {
                    Ok((_dst, parsed)) => {
                        s.refresh_fw_slot_paths();
                        s.toast(
                            false,
                            format!("Downloaded & verified LeiifaMLv2 v{}", parsed.version_string()),
                            vec!["Click Update in General Settings → Firmware to flash your keyboard.".into()],
                            cx,
                        );
                    }
                    Err(e) => s.toast(true, "Firmware download failed", vec![e], cx),
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn save_stock_default_config(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() || self.conn.usb_mode != UsbMode::StockHe101 { return; }
        let backup_path = iap::app_default_stock_backup_path();
        self.fw_task = Some(self.worker.spawn_raw(move |kb_slot, _| {
            let kb = kb_slot.as_mut().ok_or_else(|| anyhow::anyhow!("Stock keyboard not connected"))?;
            let b = madctl::backup::read_all(kb)?;
            iap::atomic_write(&backup_path, serde_json::to_string_pretty(&b)?.as_bytes())?;
            Ok(format!("Saved default Stock config to {}.", backup_path.display()))
        }));
        cx.notify();
    }

    pub fn ask_flash_firmware(&mut self, slot: FirmwareSlot, cx: &mut Context<Self>) {
        if self.busy() || self.calibrating() { return; }
        let parsed = if slot == FirmwareSlot::CustomLibhmk {
            self.fw_custom_best = FirmwareSlot::CustomLibhmk.resolve_best();
            let Some(cand) = self.fw_custom_best.as_ref() else {
                self.toast(
                    true,
                    "Firmware image not available",
                    vec!["Click \"Load .bin…\" to load and verify a LeiifaMLv2 firmware file.".into()],
                    cx,
                );
                return;
            };
            cand.parsed.clone()
        } else {
            let Some(path) = slot.locate() else {
                self.toast(
                    true,
                    "Firmware file not found",
                    vec!["Click \"Import Stock .bin…\" to load and verify your official MAD60 HE V2 stock firmware.".into()],
                    cx,
                );
                return;
            };
            match iap::parse_and_verify_file(&path, false) {
                Ok(p) => p,
                Err(e) => {
                    self.toast(true, "Firmware image failed safety verification", vec![format!("{e:#}")], cx);
                    return;
                }
            }
        };
        let power = match iap::check_power_safety() {
            Ok(msg) => msg,
            Err(e) => { self.toast(true, "Power safety check failed", vec![format!("{e:#}")], cx); return; }
        };
        self.fw_confirm = Some((slot, parsed, power));
        self.open_dialog(Dialog::FlashFirmware);
        cx.notify();
    }

    pub fn confirm_flash_firmware(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        let Some((slot, parsed, _)) = self.fw_confirm.take() else { return };
        if self.busy() || self.calibrating() { return; }
        let prog = self.fw_progress.clone();
        *prog.lock().unwrap_or_else(|e| e.into_inner()) = Some("Preparing safe USB flash…".into());
        self.fw_task = Some(self.worker.spawn_raw(move |kb_slot, wake| {
            let set_prog = |msg: &str| {
                *prog.lock().unwrap_or_else(|e| e.into_inner()) = Some(msg.to_string());
                wake();
            };
            let power_msg = iap::check_power_safety()?;
            set_prog(&format!("Power safety verified ({power_msg})…"));
            let _no_sleep = iap::SleepInhibitor::acquire();
            let backup_path = iap::app_default_stock_backup_path();
            let legacy_path = std::env::current_exe().ok()
                .and_then(|p| p.parent().map(|d| d.join("backups").join("auto-pre-flash.json")))
                .unwrap_or_else(|| PathBuf::from("backups").join("auto-pre-flash.json"));
            let mut backup_warning: Option<String> = None;
            if let Some(kb) = kb_slot.as_mut() {
                set_prog("Saving your default Stock HE 1.01 configuration to app…");
                if let Err(e) = madctl::backup::read_all(kb).and_then(|b| {
                    iap::atomic_write(&backup_path, serde_json::to_string_pretty(&b)?.as_bytes())?;
                    Ok(())
                }) {
                    backup_warning = Some(format!("Warning: default Stock config backup failed ({e:#})."));
                }
            }
            *kb_slot = None;
            set_prog("Switching keyboard into DuckBread IAP bootloader (373B:210D)…");
            iap::enter_duckbread_iap()?;
            iap::wait_for_iap(Duration::from_secs(8))?;
            iap::flash_iap_with_progress(&parsed, |msg| set_prog(msg))?;
            if slot == FirmwareSlot::CustomLibhmk {
                write_appdata_file("custom_fw_version.txt", &parsed.version_string());
            }
            set_prog("Waiting for keyboard to come back online…");
            std::thread::sleep(Duration::from_secs(3));
            let slot_title = if slot == FirmwareSlot::CustomLibhmk { "LeiifaMLv2 (8 kHz + Layered RGB)" } else { slot.title() };
            let mut note = format!("Flashed {slot_title} ({} pages) cleanly.", parsed.page_count());
            if let Some(warn) = backup_warning { note.push(' '); note.push_str(&warn); }
            let restore_path = if backup_path.is_file() { Some(backup_path) } else if legacy_path.is_file() { Some(legacy_path) } else { None };
            if slot == FirmwareSlot::StockHe101 && let Some(rp) = restore_path {
                set_prog("Restoring your saved default Stock HE 1.01 configuration…");
                match std::fs::read_to_string(&rp)
                    .map_err(anyhow::Error::from)
                    .and_then(|raw| Ok(serde_json::from_str::<madctl::backup::Backup>(&raw)?))
                {
                    Ok(backup_data) => {
                        let deadline = Instant::now() + Duration::from_secs(10);
                        let (mut restored, mut last_err) = (false, String::new());
                        while Instant::now() < deadline {
                            match madctl::device::Keyboard::open().and_then(|mut kb| {
                                let caps = madctl::features::firmware::capabilities(&proto::he_version(&mut kb)?);
                                madctl::backup::write_all(&mut kb, &caps, &backup_data)?;
                                Ok(())
                            }) {
                                Ok(()) => { restored = true; break; }
                                Err(e) => { last_err = format!("{e:#}"); std::thread::sleep(Duration::from_millis(500)); }
                            }
                        }
                        if restored { note.push_str(&format!(" Default config restored from {}.", rp.display())); }
                        else { note.push_str(&format!(" Auto-restore skipped/failed ({last_err}).")); }
                    }
                    Err(e) => {
                        note.push_str(&format!(" Auto-restore skipped/failed ({e:#})."));
                    }
                }
            }
            Ok(note)
        }));
        cx.notify();
    }

    pub fn calibrating(&self) -> bool {
        self.calib.is_some() || self.cal_start_task.is_some() || self.cal_finish_task.is_some() || self.libhmk_cal.is_some()
    }

    pub fn can_write(&self) -> bool {
        self.conn.connected && (!self.conn.unverified() || self.conn.override_unverified)
    }

    pub fn refresh_fw_slot_paths(&mut self) {
        self.fw_slot_paths = [FirmwareSlot::StockHe101.locate(), FirmwareSlot::CustomLibhmk.locate()];
        self.fw_custom_best = FirmwareSlot::CustomLibhmk.resolve_best();
        self.default_stock_backup_exists = iap::app_default_stock_backup_path().is_file();
    }

    pub fn reconnect(&mut self, cx: &mut Context<Self>) {
        if self.calibrating() || self.flashing() { return; }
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
            self.nav_from = (p.rail() == self.page.rail()).then(|| pages::nav_index(self.page));
            self.nav_anim += 1;
            self.page_anim += 1;
            self.help_hover = None;
            self.help_pinned = None;
        }
        self.page = p;
        if p == Page::General { self.refresh_fw_slot_paths(); }
        if p == Page::Backups { self.refresh_backups(); }
        self.drag = None;
        self.libhmk_clear_drag();
        if self.slider.take().is_some() || self.color_drag.take().is_some() { self.drafts.end_group(); }
        let ended_hmk = self.libhmk_slider.take().is_some() || self.libhmk_color_drag.take().is_some();
        if ended_hmk && let Some(base) = self.libhmk_drag_base.take() && let Some(now) = self.libhmk.as_ref() && !now.settings_eq(&base) {
            self.push_libhmk_undo(base);
        } else {
            self.libhmk_drag_base = None;
        }
        self.libhmk_confirm_action = None;
        self.backup_confirm = None;
        self.clear_all_inputs_and_menus();
        self.commit_profile_rename();
        self.profile_icon_picker_open = false;
        self.profile_menu_open = false;
        self.compact_tooltip = None;
        self.sync_live();
    }

    // ------------------------------------------------------------ Toasts & Apply

    pub fn toast(&mut self, error: bool, title: impl Into<String>, lines: Vec<String>, cx: &mut Context<Self>) {
        let id = self.next_toast;
        self.next_toast += 1;
        self.toasts.push(Toast { id, error, title: title.into(), lines: lines.into_iter().filter(|l| !l.is_empty()).collect() });
        if self.toasts.len() > 4 { self.toasts.remove(0); }
        if !error {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let _ = this.update(cx, |s, cx| { s.toasts.retain(|t| t.id != id); cx.notify(); });
            }).detach();
        }
        cx.notify();
    }

    pub fn close_toast(&mut self, id: u64) { self.toasts.retain(|t| t.id != id); }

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
                Status::Mismatch(lines) => self.toast(true, format!("{}: the keyboard stored something else", r.area.name()), lines.clone(), cx),
                Status::Changed(lines) => {
                    let mut l = vec!["It changed since it was read, so this part wasn't written. Your edits are kept; check them and Apply again.".to_string()];
                    l.extend(lines.iter().take(4).cloned());
                    self.toast(true, format!("{}: not written", r.area.name()), l, cx);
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

    // ------------------------------------------------------------ Stock Switches, Calibration & Values

    pub fn set_switch_type(&mut self, t: u8) {
        if self.selected.is_empty() || self.calibrating() { return; }
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| draft::set_switch_type(d, &keys, t));
    }

    pub fn sel_switch_same(&self) -> Option<u8> {
        let t = self.sel_types();
        let f = *t.first()?;
        t.iter().all(|&x| x == f).then_some(f)
    }

    pub fn unapplied_switch_keys(&self) -> Vec<usize> {
        match (self.stored(), self.draft()) {
            (Some(s), Some(d)) => self.cal_keys().into_iter().filter(|&i| s.switch_types[i] != d.switch_types[i]).collect(),
            _ => Vec::new(),
        }
    }

    pub fn cal_keys(&self) -> BTreeSet<usize> {
        if self.selected.is_empty() { all_keys() } else { self.selected.clone() }
    }

    pub fn ask_calibrate(&mut self) {
        if self.calibrating() || self.busy() { return; }
        self.cal_targets = self.cal_keys();
        self.open_dialog(Dialog::Calibrate);
    }

    pub fn open_dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.dlg_anim += 1;
        self.help_pinned = None;
    }

    pub fn start_calibration(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        if self.calibrating() || !self.conn.connected { return; }
        self.cal_start_task = Some(self.worker.spawn(|kb, caps| {
            caps.require(caps.calibration, "Calibration")?;
            proto::calibration_start(kb)
        }));
        cx.notify();
    }

    pub fn finish_calibration(&mut self, cx: &mut Context<Self>) {
        if self.calib.is_none() || self.cal_finish_task.is_some() { return; }
        if self.calib.as_ref().is_some_and(|c| c.preview) {
            self.calib = None;
            self.worker.set_live_gap(None);
            self.sync_live();
            self.toast(false, "Preview closed", vec!["Nothing was sent to the keyboard.".into()], cx);
            return;
        }
        self.cal_finish_task = Some(self.worker.spawn(|kb, caps| {
            caps.require(caps.calibration, "Calibration")?;
            proto::calibration_finish(kb)?;
            proto::calibration_status(kb)
        }));
        cx.notify();
    }

    fn calibration_done(&mut self, status: Vec<u8>, cx: &mut Context<Self>) {
        let Some(c) = self.calib.take() else { return };
        self.worker.set_live_gap(None);
        self.sync_live();
        self.swing = SwingMeter::new();
        let not_cal: Vec<usize> = c.progress.targets.iter().copied().filter(|&i| status.get(i).is_none_or(|&b| b == 0)).collect();
        let left = c.progress.left();
        let n = c.progress.targets.len();
        let names = |v: &[usize]| v.iter().take(8).map(|&i| draft::key_name(i)).collect::<Vec<_>>().join(", ");
        let all_cal = LAYOUT.iter().filter(|k| status.get(proto::key_index(k.row as usize, k.col as usize)).is_some_and(|&b| b != 0)).count();
        self.cal_status = Some(status);
        let mut lines = vec![format!("The keyboard reports {all_cal} of {} keys calibrated.", LAYOUT.len())];
        if !left.is_empty() { lines.push(format!("Not pressed fully: {}. Calibrate those again.", names(&left))); }
        if not_cal.is_empty() && left.is_empty() {
            self.toast(false, format!("Calibration saved for {n} {}", if n == 1 { "key" } else { "keys" }), lines, cx);
        } else {
            if !not_cal.is_empty() { lines.push(format!("Not calibrated: {}.", names(&not_cal))); }
            self.toast(true, "Calibration saved, but check these keys", lines, cx);
        }
    }

    pub fn stored(&self) -> Option<&Perf> { self.drafts.stored() }
    pub fn draft(&self) -> Option<&Perf> { self.drafts.draft() }
    pub fn competitive(&self) -> bool { self.draft().is_some_and(|d| d.competitive) }
    pub fn types(&self) -> Option<&[u8]> { self.draft().map(|d| d.switch_types.as_slice()) }
    fn sel_types(&self) -> Vec<u8> { self.types().map_or_else(Vec::new, |t| self.selected.iter().map(|&i| t[i]).collect()) }
    pub fn sel_switch(&self) -> u8 { self.sel_types().first().copied().unwrap_or(perf::MODEL_SWITCH_TYPE) }

    pub fn range(&self, f: Field) -> (f32, f32, f32) {
        let comp = self.competitive();
        let lims: Vec<TravelLimits> = self.sel_types().iter().map(|&t| TravelLimits::for_switch(t, comp)).collect();
        let lim0 = TravelLimits::web_default(comp);
        match f {
            Field::Actuation => (lim0.travel_min, lims.iter().map(|l| l.limit).fold(f32::MAX, f32::min).min(lim0.limit), lim0.travel_step),
            Field::RtPress | Field::RtRelease => (lim0.rt_min, lims.iter().map(|l| l.rt_cap()).fold(f32::MAX, f32::min).min(lim0.rt_cap()), lim0.rt_step),
            Field::DzTop | Field::DzBottom => (perf::DEADZONE_MIN_MM, perf::DEADZONE_MAX_MM, perf::DEADZONE_STEP_MM),
            Field::LightBrightness | Field::LightSpeed => (1.0, 100.0, 1.0),
        }
    }

    pub fn per_key(f: Field) -> bool { matches!(f, Field::Actuation | Field::RtPress | Field::RtRelease) }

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
        if !Self::per_key(f) { return Val::Same(Self::read_field(d, f, 0)); }
        fold_mm_val(self.selected.iter().map(|&i| Self::read_field(d, f, i)), Val::None)
    }

    pub fn field_enabled(&self, f: Field) -> bool {
        let Some(d) = self.draft() else { return false };
        match f {
            Field::LightBrightness => !self.light_locked && d.light.effect.info().is_none_or(|i| i.uses_brightness),
            Field::LightSpeed => !self.light_locked && d.light.effect.info().is_some_and(|i| i.uses_speed),
            _ => !Self::per_key(f) || !self.selected.is_empty(),
        }
    }

    pub fn set_field(&mut self, f: Field, v: f32) {
        if !self.field_enabled(f) { return; }
        let (lo, hi, step) = self.range(f);
        if f.is_percent() {
            let pct = v.round().clamp(lo, hi) as u8;
            match f {
                Field::LightBrightness => {
                    let raw = if pct >= 100 { lighting::BRIGHTNESS_MAX } else { lighting::brightness_from_percent(pct).unwrap_or(lighting::BRIGHTNESS_MIN) };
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
            Field::RtPress => keys.iter().for_each(|&i| { d.rt[i].press = v; if !split { d.rt[i].release = v; } }),
            Field::RtRelease => keys.iter().for_each(|&i| d.rt[i].release = v),
            Field::DzTop => d.deadzone.top = v,
            Field::DzBottom => d.deadzone.bottom = v,
            Field::LightBrightness | Field::LightSpeed => {}
        });
    }

    pub fn step_field(&mut self, f: Field, dir: f32) {
        let (_, _, step) = self.range(f);
        if let Some(v) = self.value(f).thumb() { self.set_field(f, v + dir * step); }
    }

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
        if self.selected.is_empty() { return; }
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| keys.iter().for_each(|&i| d.rt[i].on = on));
    }

    pub fn rt_split(&self) -> bool {
        self.split_ui || self.draft().is_some_and(|d| self.selected.iter().any(|&i| !draft::same_mm(d.rt[i].press, d.rt[i].release)))
    }

    pub fn set_rt_split(&mut self, on: bool) {
        self.split_ui = on;
        if !on {
            let keys: Vec<usize> = self.selected.iter().copied().collect();
            self.drafts.edit(|d| keys.iter().for_each(|&i| { let p: Rt = d.rt[i]; d.rt[i].release = p.press; }));
        }
    }

    pub fn set_competitive(&mut self, on: bool) { self.drafts.edit(|d| d.competitive = on); }
    pub fn set_false_touch(&mut self, on: bool) { self.drafts.edit(|d| d.false_touch = on); }
    pub fn undo(&mut self) { self.drafts.undo(); self.sync_main_hsv(false); }
    pub fn redo(&mut self) { self.drafts.redo(); self.sync_main_hsv(false); }
    pub fn revert(&mut self) { self.drafts.revert(); self.sync_main_hsv(false); }

    // ------------------------------------------------------------ Stock Lighting

    pub fn sync_main_hsv(&mut self, force_lift: bool) {
        if let Some(d) = self.draft() {
            let cur = hsv_to_rgb(self.main_hsv.0, self.main_hsv.1, self.main_hsv.2);
            let cur_matches = !force_lift && (cur == d.light.color || (d.light.effect != Effect::Off && lighting::LightInfo { color: cur, ..d.light }.expected_readback(None).color == d.light.color));
            if !cur_matches { self.main_hsv = rgb_to_hsv(d.light.color.full_value()); }
        }
    }

    pub fn set_light_effect(&mut self, effect: Effect) {
        if !self.light_locked { self.drafts.edit(|d| d.light.effect = effect); }
    }

    pub fn set_light_color(&mut self, c: Rgb) {
        if !self.light_locked {
            self.main_hsv = rgb_to_hsv(c);
            self.drafts.edit(|d| d.light.color = c);
        }
    }

    pub fn set_paint_color(&mut self, c: Rgb, apply_to_selected: bool) {
        self.paint_color = c;
        self.paint_hsv = rgb_to_hsv(c);
        if apply_to_selected && !self.selected.is_empty() && !self.light_locked { self.paint_selected(c); }
    }

    pub fn paint_selected(&mut self, c: Rgb) {
        if self.selected.is_empty() || self.light_locked { return; }
        let keys: Vec<usize> = self.selected.iter().copied().collect();
        self.drafts.edit(|d| draft::set_custom_color(d, &keys, c));
    }

    pub fn pick_color_from_selected(&mut self) {
        if let Some(d) = self.draft()
            && let Some(&i) = self.selected.iter().next()
            && let Some(&c) = d.custom_colors.rows.get(i / proto::COLS).and_then(|row| row.get(i % proto::COLS))
        {
            self.paint_color = c;
            self.paint_hsv = rgb_to_hsv(c);
        }
    }

    pub fn color_value(&self, target: ColorTarget) -> Rgb {
        match target {
            ColorTarget::Main => if self.draft().is_some() { hsv_to_rgb(self.main_hsv.0, self.main_hsv.1, self.main_hsv.2) } else { Rgb::BLACK },
            ColorTarget::Paint => self.paint_color,
        }
    }

    pub fn color_hsv(&self, target: ColorTarget) -> (f32, f32, f32) {
        match target { ColorTarget::Main => self.main_hsv, ColorTarget::Paint => self.paint_hsv }
    }

    pub fn start_color_drag(&mut self, target: ColorTarget, part: ColorPart, pos: gpui::Point<Pixels>) {
        if self.light_locked || self.draft().is_none() { return; }
        self.clear_all_inputs_and_menus();
        self.drafts.begin_group();
        self.color_drag = Some(ColorDrag { target, part });
        self.color_from_mouse(pos);
    }

    pub fn color_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some((target, part)) = self.color_drag.as_ref().map(|d| (d.target, d.part)) else { return };
        let Some(b) = self.color_bounds.borrow().get(&(target, part)).copied() else { return };
        let hsv = hsv_from_drag(part, pos, b, self.color_hsv(target));
        let rgb = hsv_to_rgb(hsv.0, hsv.1, hsv.2);
        match target {
            ColorTarget::Main => { self.main_hsv = hsv; self.drafts.edit(|d| d.light.color = rgb); }
            ColorTarget::Paint => { self.paint_hsv = hsv; self.paint_color = rgb; if !self.selected.is_empty() { self.paint_selected(rgb); } }
        }
    }

    pub fn start_hex_editing(&mut self, target: ColorTarget) {
        if self.light_locked || self.draft().is_none() { return; }
        self.editing = None;
        self.rgb_editing = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        self.hex_editing = Some((target, self.color_value(target).to_string()));
    }

    fn commit_hex_editing(&mut self) {
        if let Some((target, text)) = self.hex_editing.take() && let Ok(c) = text.parse::<Rgb>() {
            match target { ColorTarget::Main => self.set_light_color(c), ColorTarget::Paint => self.set_paint_color(c, true) }
        }
    }

    pub fn start_rgb_editing(&mut self, target: ColorTarget, chan: u8) {
        if self.light_locked || self.draft().is_none() { return; }
        self.editing = None;
        self.hex_editing = None;
        self.light_menu = None;
        self.libhmk_preset_menu_open = false;
        let c = self.color_value(target);
        let cur = match chan { 0 => c.r, 1 => c.g, _ => c.b };
        self.rgb_editing = Some((target, chan, cur.to_string()));
    }

    fn commit_rgb_editing(&mut self) {
        if let Some((target, chan, text)) = self.rgb_editing.take() && let Ok(val) = text.trim().parse::<u16>() {
            let v = val.min(255) as u8;
            let mut c = self.color_value(target);
            match chan { 0 => c.r = v, 1 => c.g = v, _ => c.b = v }
            match target { ColorTarget::Main => self.set_light_color(c), ColorTarget::Paint => self.set_paint_color(c, true) }
        }
    }

    // ------------------------------------------------------------ Stock Remap, Macros & Advanced Keys

    pub fn assign_keycode(&mut self, code: u16) {
        if self.selected.is_empty() || self.draft().is_none() { return; }
        let (layer, keys) = (self.active_layer, self.selected.iter().copied().collect::<Vec<_>>());
        self.drafts.edit(|d| draft::set_keymap_codes(d, layer, &keys, code));
    }

    pub fn reset_selected_keys(&mut self) {
        if self.selected.is_empty() || self.draft().is_none() { return; }
        let (layer, keys) = (self.active_layer, self.selected.iter().copied().collect::<Vec<_>>());
        self.drafts.edit(|d| draft::reset_keymap_keys(d, layer, &keys));
    }

    pub fn apply_preset(&mut self, preset: RemapPreset) {
        if self.draft().is_none() { return; }
        let layer = self.active_layer;
        self.drafts.edit(|d| draft::apply_remap_preset(d, layer, preset));
    }

    pub fn macro_add_key(&mut self, key: u8, cx: &mut Context<Self>) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        let delay = MACRO_DELAY_DEFAULT_MS;
        match self.macro_add_mode {
            remap::MacroAddMode::Tap => acts.extend([MacroAction::Down(key), MacroAction::Delay(delay), MacroAction::Up(key), MacroAction::Delay(delay)]),
            remap::MacroAddMode::Down => acts.extend([MacroAction::Down(key), MacroAction::Delay(delay)]),
            remap::MacroAddMode::Up => acts.extend([MacroAction::Up(key), MacroAction::Delay(delay)]),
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
        self.drafts.edit(|d| { let _ = draft::set_macro_actions(d, slot, Vec::new()); });
    }

    pub fn macro_move_step(&mut self, from: usize, to: usize) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        if from < acts.len() && to < acts.len() {
            acts.swap(from, to);
            self.macro_delay_edit = None;
            self.drafts.edit(|p| { let _ = draft::set_macro_actions(p, slot, acts); });
        }
    }

    pub fn macro_delete_step(&mut self, idx: usize) {
        let Some(d) = self.draft() else { return };
        let slot = self.active_macro;
        let mut acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
        if idx < acts.len() {
            acts.remove(idx);
            self.macro_delay_edit = None;
            self.drafts.edit(|p| { let _ = draft::set_macro_actions(p, slot, acts); });
        }
    }

    pub fn start_macro_delay_edit(&mut self, idx: usize) {
        let ms = self.draft().and_then(|d| d.macros.macros.get(self.active_macro)).and_then(|v| v.get(idx))
            .and_then(|a| match *a { MacroAction::Delay(ms) => Some(ms), _ => None });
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
        self.drafts.edit(|p| { if let Err(e) = draft::set_macro_actions(p, slot, acts) { err_msg = Some(format!("{e:#}")); } });
        if let Some(msg) = err_msg { self.toast(true, "Macro buffer full", vec![msg], cx); }
    }

    pub fn open_new_adv_editor(&mut self, kind: u8) {
        let mut sel = self.selected.iter().copied();
        let (pos1, pos2) = (sel.next().map(|i| ((i / COLS) as u8, (i % COLS) as u8)), sel.next().map(|i| ((i / COLS) as u8, (i % COLS) as u8)));
        let travel = (self.draft().and_then(|d| self.selected.iter().next().map(|&i| d.actuation[i])).unwrap_or(1.60)
            .clamp(madctl::features::advanced::PAIR_TRAVEL_MIN_MM, madctl::features::advanced::PAIR_TRAVEL_MAX_MM) * 50.0).round() / 50.0;
        let layer = self.active_layer;
        self.adv_key_search.clear();
        self.adv_key_search_active = false;
        let pick_pair = if pos1.is_some() && pos2.is_none() { 1 } else { 0 };
        self.adv_editor = Some(match kind {
            0 | 1 => {
                self.active_layer = Layer::WinBase;
                let socd = kind == 1;
                advanced::AdvEditor::Pair {
                    slot: None, is_socd: socd,
                    mode: if socd { PairMode::SocdLastInput } else { PairMode::RappySnappy },
                    key1: pos1, key2: pos2, travel_mm: travel, rapid_trigger: socd, picking_key: pick_pair,
                }
            }
            2 => advanced::AdvEditor::Dks { layer, target: pos1, rows: [(0, [DksEvent::None; 4]); 4], picking_row: None, picking_trigger: pos1.is_none() },
            3 => advanced::AdvEditor::ModTap { layer, target: pos1, tap: 0x0029, hold: 0x00E0, hold_ms: 200, picking_action: None, picking_trigger: pos1.is_none() },
            _ => advanced::AdvEditor::Toggle { layer, target: pos1, key: 0x00E1, picking_action: false, picking_trigger: pos1.is_none() },
        });
    }

    pub fn commit_adv_editor(&mut self, cx: &mut Context<Self>) { advanced::commit_editor(self, cx); }

    // ------------------------------------------------------------ Selection, Sliders & Number Boxes

    pub fn key_down(&mut self, i: usize) {
        self.clear_text_edits();
        self.libhmk_socd_swap = false;
        if self.conn.usb_mode != UsbMode::CustomLibhmk && self.page == Page::Advanced
            && let Some(ed) = &mut self.adv_editor && ed.accepts_keyboard_click()
        {
            ed.on_keyboard_click((i / COLS) as u8, (i % COLS) as u8);
            self.drag = None;
            return;
        }
        if self.page == Page::Remap {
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
        if add { self.selected.insert(i); } else { self.selected.remove(&i); }
    }

    pub fn key_drag(&mut self, i: usize, e: &MouseMoveEvent) -> bool {
        if e.pressed_button != Some(MouseButton::Left) { self.drag = None; return false; }
        match self.drag { Some(true) => self.selected.insert(i), Some(false) => self.selected.remove(&i), None => false }
    }

    pub fn select_all(&mut self) { self.selected = all_keys(); self.libhmk_socd_swap = false; }

    pub fn select_key_group(&mut self, g: KeyGroup) {
        self.selected.clear();
        for k in LAYOUT {
            let hit = match g {
                KeyGroup::Wasd => matches!(k.label, "W" | "A" | "S" | "D"),
                KeyGroup::Alphas => k.label.len() == 1 && k.label.as_bytes()[0].is_ascii_alphabetic(),
                KeyGroup::Modifiers => matches!(k.label, "Left Shift" | "Right Shift" | "Left Ctrl" | "Right Ctrl" | "Left Alt" | "Right Alt" | "Left Win" | "Caps Lock" | "Tab" | "Enter" | "Backspace" | "Space" | "Menu" | "Fn"),
            };
            if hit { self.selected.insert(proto::key_index(k.row as usize, k.col as usize)); }
        }
        self.libhmk_socd_swap = false;
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.split_ui = false;
        self.libhmk_rt_split = false;
        self.libhmk_socd_swap = false;
    }

    pub fn slider_from_mouse(&mut self, pos: gpui::Point<Pixels>) {
        let Some((f, vertical)) = self.slider.as_ref().map(|s| (s.field, s.vertical)) else { return };
        let Some(b) = self.slider_bounds.borrow().get(&f).copied() else { return };
        let (lo, hi, _) = self.range(f);
        self.set_field(f, lo + drag_frac(pos, b, vertical) * (hi - lo));
    }

    pub fn start_slider(&mut self, f: Field, vertical: bool, pos: gpui::Point<Pixels>) {
        if !self.field_enabled(f) { return; }
        self.clear_all_inputs_and_menus();
        self.drafts.begin_group();
        self.slider = Some(SliderDrag { field: f, vertical });
        self.slider_from_mouse(pos);
    }

    fn end_drags(&mut self, cx: &mut Context<Self>) -> bool {
        let ended_drag = self.drag.take().is_some();
        let ended_stock = self.slider.take().is_some() | self.color_drag.take().is_some();
        if ended_stock { self.drafts.end_group(); }
        let ended_hmk = self.libhmk_slider.take().is_some() | self.libhmk_color_drag.take().is_some();
        if ended_hmk
            && let Some(base) = self.libhmk_drag_base.take()
            && let Some(now) = self.libhmk.as_ref()
            && !now.settings_eq(&base)
        {
            self.push_libhmk_undo(base);
            cx.notify();
        }
        ended_drag || ended_stock || ended_hmk || self.libhmk_clear_drag()
    }

    pub fn start_editing(&mut self, f: Field) {
        if self.field_enabled(f) {
            self.clear_all_inputs_and_menus();
            let text = self.value(f).get().map(|v| if f.is_percent() { format!("{v:.0}") } else { format!("{v:.2}") }).unwrap_or_default();
            self.editing = Some((f, text));
        }
    }

    fn commit_editing(&mut self) {
        if let Some((f, text)) = self.editing.take() && let Ok(v) = text.replace(',', ".").trim().parse::<f32>() {
            self.set_field(f, v);
        }
    }

    // ------------------------------------------------------------ Keyboard Input & Focus Navigation

    fn typed_char(k: &gpui::Keystroke) -> Option<char> {
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform { return None; }
        if let Some(ch) = k.key_char.as_deref().and_then(|s| s.chars().next()).filter(|c| !c.is_control()) { return Some(ch); }
        (k.key.len() == 1 && !k.modifiers.shift).then(|| k.key.chars().next().filter(|c| !c.is_control())).flatten()
    }

    fn sanitize_hex_paste(clip: &str) -> String {
        let trimmed = clip.trim();
        let digits: String = trimmed.chars().filter(|c| c.is_ascii_hexdigit()).take(6).collect();
        if digits.is_empty() { String::new() } else if trimmed.starts_with('#') { format!("#{digits}") } else { digits }
    }

    fn commit_accent_hex_editing(&mut self) {
        if let Some(raw) = self.accent_hex_editing.take() {
            let clean = raw.trim().trim_start_matches('#');
            if clean.len() == 6 && let Ok(val) = u32::from_str_radix(clean, 16) { theme::set_accent(val); }
        }
    }

    fn sanitize_decimal_paste(clip: &str, is_int: bool, max_len: usize) -> String {
        let (mut out, mut has_dot) = (String::new(), false);
        for c in clip.trim().chars() {
            if out.len() >= max_len { break; }
            if c.is_ascii_digit() { out.push(c); }
            else if !is_int && (c == '.' || c == ',') && !has_dot { out.push('.'); has_dot = true; }
        }
        out
    }

    /// Unified single-line input handler: `Some(true)` = Enter, `Some(false)` = Escape, `None` = edited.
    fn edit_key_buf(
        text: &mut String,
        k: &gpui::Keystroke,
        ch: Option<char>,
        cx: &mut Context<Self>,
        on_paste: impl FnOnce(&mut String, &str),
        on_char: impl FnOnce(&mut String, char),
    ) -> Option<bool> {
        let ctrl = k.modifiers.control;
        match k.key.as_str() {
            "enter" => Some(true),
            "escape" => Some(false),
            "a" | "backspace" if ctrl => { text.clear(); None }
            "backspace" => { text.pop(); None }
            "v" if ctrl => {
                if let Some(clip) = cx.read_from_clipboard().and_then(|i| i.text()) { on_paste(text, &clip); }
                None
            }
            _ => {
                if let Some(c) = ch { on_char(text, c); }
                None
            }
        }
    }

    fn edit_digits_key(text: &mut String, max_len: usize, k: &gpui::Keystroke, ch: Option<char>, cx: &mut Context<Self>) -> Option<bool> {
        Self::edit_key_buf(text, k, ch, cx,
            |t, clip| { let cl: String = clip.chars().filter(|c| c.is_ascii_digit()).take(max_len).collect(); if !cl.is_empty() { *t = cl; } },
            |t, c| if c.is_ascii_digit() && t.len() < max_len { t.push(c); },
        )
    }

    fn edit_decimal_key(text: &mut String, is_int: bool, max_len: usize, k: &gpui::Keystroke, ch: Option<char>, cx: &mut Context<Self>) -> Option<bool> {
        Self::edit_key_buf(text, k, ch, cx,
            |t, clip| { let cl = Self::sanitize_decimal_paste(clip, is_int, max_len); if !cl.is_empty() { *t = cl; } },
            |t, c| if t.len() < max_len && (c.is_ascii_digit() || (!is_int && (c == '.' || c == ',') && !t.contains('.') && !t.contains(','))) { t.push(c); },
        )
    }

    fn edit_hex_key(text: &mut String, k: &gpui::Keystroke, ch: Option<char>, cx: &mut Context<Self>) -> Option<bool> {
        Self::edit_key_buf(text, k, ch, cx,
            |t, clip| { let cl = Self::sanitize_hex_paste(clip); if !cl.is_empty() { *t = cl; } },
            |t, c| if t.len() < 7 && (c.is_ascii_hexdigit() || (c == '#' && t.is_empty())) { t.push(c); },
        )
    }

    fn edit_search_key(buf: &mut String, active: &mut bool, max_len: usize, k: &gpui::Keystroke, cx: &mut Context<Self>) {
        let (ctrl, alt, plat) = (k.modifiers.control, k.modifiers.alt, k.modifiers.platform);
        match k.key.as_str() {
            "escape" => if buf.is_empty() { *active = false; } else { buf.clear(); },
            "enter" => *active = false,
            "a" | "backspace" if ctrl => buf.clear(),
            "backspace" => { buf.pop(); }
            "v" if ctrl => if let Some(clip) = cx.read_from_clipboard().and_then(|i| i.text()) {
                for c in clip.chars().filter(|c| !c.is_control()) {
                    if buf.chars().count() >= max_len { break; }
                    buf.push(c);
                }
            },
            "space" if !ctrl && !alt && !plat => if buf.chars().count() < max_len { buf.push(' '); },
            _ if !ctrl && !alt && !plat => {
                if let Some(ch) = k.key_char.as_deref().and_then(|s| s.chars().next()).filter(|c| !c.is_control()) {
                    if buf.chars().count() < max_len { buf.push(ch); }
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

    fn nav_pages_for_rail(rail: usize) -> &'static [Page] {
        match rail {
            0 => &[Page::Quick, Page::Actuation, Page::Rapid, Page::Lighting, Page::Remap, Page::Advanced],
            1 => &[Page::General, Page::Switch, Page::Backups],
            _ => &[Page::Help],
        }
    }

    fn focus_stops(&self) -> Vec<FocusArea> {
        let mut stops = vec![FocusArea::Rail(0), FocusArea::Rail(1), FocusArea::Rail(2)];
        stops.extend((0..Self::nav_pages_for_rail(self.page.rail()).len()).map(FocusArea::Sidebar));
        if self.page.has_keyboard() { stops.push(FocusArea::Keyboard); }
        stops.push(FocusArea::PrimaryAction);
        stops
    }

    fn cycle_focus(&mut self, reverse: bool) {
        let stops = self.focus_stops();
        if stops.is_empty() { return; }
        let next = match self.focus_area.and_then(|cur| stops.iter().position(|&s| s == cur)) {
            Some(pos) => stops[if reverse { (pos + stops.len() - 1) % stops.len() } else { (pos + 1) % stops.len() }],
            None => if reverse { *stops.last().unwrap() } else { stops[0] },
        };
        self.focus_area = Some(next);
        if next == FocusArea::Keyboard {
            self.kb_focus_key = self.selected.iter().next().copied().or_else(|| led_to_matrix(0));
        }
    }

    fn move_kb_focus(&mut self, dir: &str) {
        let mut row_x = [0.0f32; 5];
        let geom: Vec<(usize, u8, f32)> = LAYOUT.iter().map(|k| {
            let r = (k.row as usize).min(4);
            let cx_u = row_x[r] + k.width * 0.5;
            row_x[r] += k.width;
            (proto::key_index(k.row as usize, k.col as usize), k.row, cx_u)
        }).collect();
        if geom.is_empty() { return; }
        let cur_idx = self.kb_focus_key.and_then(|cur| geom.iter().position(|&(m, _, _)| m == cur)).unwrap_or(0);
        let (cur_m, cur_row, cur_x) = geom[cur_idx];
        let next_m = match dir {
            "left" | "right" => {
                let row_keys: Vec<usize> = geom.iter().filter(|&&(_, r, _)| r == cur_row).map(|&(m, _, _)| m).collect();
                let pos = row_keys.iter().position(|&m| m == cur_m).unwrap_or(0);
                row_keys[if dir == "left" { pos.saturating_sub(1) } else { (pos + 1).min(row_keys.len() - 1) }]
            }
            "up" | "down" => {
                let target_row = if dir == "up" { cur_row.saturating_sub(1) } else { (cur_row + 1).min(4) };
                if target_row == cur_row { cur_m } else {
                    geom.iter().filter(|&&(_, r, _)| r == target_row)
                        .min_by(|a, b| (a.2 - cur_x).abs().total_cmp(&(b.2 - cur_x).abs()))
                        .map(|&(m, _, _)| m).unwrap_or(cur_m)
                }
            }
            _ => cur_m,
        };
        self.kb_focus_key = Some(next_m);
    }

    fn on_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let (ctrl, alt, shift) = (k.modifiers.control, k.modifiers.alt, k.modifiers.shift);
        let ch = Self::typed_char(k);

        if let Some((_, text)) = &mut self.macro_delay_edit {
            match Self::edit_digits_key(text, 5, k, ch, cx) { Some(true) => self.commit_macro_delay_edit(cx), Some(false) => self.macro_delay_edit = None, None => {} }
            cx.notify(); return;
        }
        if self.remap_search_active { Self::edit_search_key(&mut self.remap_search, &mut self.remap_search_active, 40, k, cx); cx.notify(); return; }
        if self.libhmk_remap_search_active { Self::edit_search_key(&mut self.libhmk_remap_search, &mut self.libhmk_remap_search_active, 40, k, cx); cx.notify(); return; }
        if let Some((_, text)) = &mut self.profile_editing {
            let eff_ch = if k.key == "space" && !ctrl && !alt && !k.modifiers.platform { Some(' ') } else { ch };
            let res = Self::edit_key_buf(text, k, eff_ch, cx,
                |t, clip| for c in clip.chars().filter(|c| !c.is_control()) { if t.chars().count() >= 24 { break; } t.push(c); },
                |t, c| if t.chars().count() < 24 { t.push(c); },
            );
            match res { Some(true) => self.commit_profile_rename(), Some(false) => self.profile_editing = None, None => {} }
            cx.notify(); return;
        }
        if self.adv_key_search_active { Self::edit_search_key(&mut self.adv_key_search, &mut self.adv_key_search_active, 32, k, cx); cx.notify(); return; }
        if let Some((_, _, text)) = &mut self.rgb_editing {
            match Self::edit_digits_key(text, 3, k, ch, cx) { Some(true) => self.commit_rgb_editing(), Some(false) => self.rgb_editing = None, None => {} }
            cx.notify(); return;
        }
        if let Some((_, text)) = &mut self.hex_editing {
            match Self::edit_hex_key(text, k, ch, cx) { Some(true) => self.commit_hex_editing(), Some(false) => self.hex_editing = None, None => {} }
            cx.notify(); return;
        }
        if let Some(text) = &mut self.accent_hex_editing {
            match Self::edit_hex_key(text, k, ch, cx) { Some(true) => self.commit_accent_hex_editing(), Some(false) => self.accent_hex_editing = None, None => {} }
            cx.notify(); return;
        }
        if let Some((_, text)) = &mut self.libhmk_rgb_editing {
            match Self::edit_digits_key(text, 3, k, ch, cx) { Some(true) => self.commit_libhmk_rgb_editing(cx), Some(false) => self.libhmk_rgb_editing = None, None => {} }
            cx.notify(); return;
        }
        if let Some(text) = &mut self.libhmk_hex_editing {
            match Self::edit_hex_key(text, k, ch, cx) { Some(true) => self.commit_libhmk_hex_editing(cx), Some(false) => self.libhmk_hex_editing = None, None => {} }
            cx.notify(); return;
        }
        if let Some((f, text)) = &mut self.libhmk_num_editing {
            let is_int = f.is_int();
            match Self::edit_decimal_key(text, is_int, 5, k, ch, cx) { Some(true) => self.commit_libhmk_num_editing(cx), Some(false) => self.libhmk_num_editing = None, None => {} }
            cx.notify(); return;
        }
        if let Some((f, text)) = &mut self.editing {
            let is_int = f.is_percent();
            match Self::edit_decimal_key(text, is_int, 5, k, ch, cx) { Some(true) => self.commit_editing(), Some(false) => self.editing = None, None => {} }
            cx.notify(); return;
        }

        let modal_open = self.dialog.is_some();
        let key = k.key.as_str();
        if alt && !ctrl && !shift && !modal_open && !self.calibrating() {
            let target = match key {
                "1" => Some(Page::Quick), "2" => Some(Page::Actuation), "3" => Some(Page::Rapid),
                "4" => Some(Page::Lighting), "5" => Some(Page::Remap), "6" => Some(Page::Advanced),
                _ => None,
            };
            if let Some(p) = target { self.set_page(p); cx.notify(); return; }
        }
        if !ctrl && !alt && key == "tab" && !modal_open && !self.calibrating() {
            self.cycle_focus(shift); cx.notify(); return;
        }
        if !ctrl && !alt && !modal_open && !self.calibrating() && let Some(area) = self.focus_area {
            match area {
                FocusArea::Rail(i) => match key {
                    "enter" | "space" => { self.set_page(match i { 0 => Page::Quick, 1 => Page::General, _ => Page::Help }); cx.notify(); return; }
                    "up" => { self.focus_area = Some(FocusArea::Rail((i + 2) % 3)); cx.notify(); return; }
                    "down" => { self.focus_area = Some(FocusArea::Rail((i + 1) % 3)); cx.notify(); return; }
                    _ => {}
                },
                FocusArea::Sidebar(i) => {
                    let pages = Self::nav_pages_for_rail(self.page.rail());
                    if !pages.is_empty() {
                        let cur = i.min(pages.len() - 1);
                        match key {
                            "up" => { self.focus_area = Some(FocusArea::Sidebar((cur + pages.len() - 1) % pages.len())); cx.notify(); return; }
                            "down" => { self.focus_area = Some(FocusArea::Sidebar((cur + 1) % pages.len())); cx.notify(); return; }
                            "enter" | "space" => { self.set_page(pages[cur]); cx.notify(); return; }
                            _ => {}
                        }
                    }
                }
                FocusArea::Keyboard if self.page.has_keyboard() => match key {
                    "left" | "right" | "up" | "down" => { self.move_kb_focus(key); cx.notify(); return; }
                    "space" | "enter" => if let Some(idx) = self.kb_focus_key {
                        if self.conn.usb_mode != UsbMode::CustomLibhmk && self.page == Page::Advanced && let Some(ed) = &mut self.adv_editor && ed.accepts_keyboard_click() {
                            ed.on_keyboard_click((idx / COLS) as u8, (idx % COLS) as u8);
                        } else if !self.selected.remove(&idx) {
                            self.selected.insert(idx);
                        }
                        self.libhmk_socd_swap = false;
                        cx.notify(); return;
                    },
                    _ => {}
                },
                FocusArea::PrimaryAction if matches!(key, "enter" | "space") => {
                    if self.conn.usb_mode == UsbMode::CustomLibhmk {
                        if self.libhmk_is_dirty() && !self.busy() { self.open_dialog(Dialog::CustomReview); }
                    } else if self.drafts.is_dirty() && self.can_write() && !self.busy() {
                        self.open_dialog(Dialog::Review);
                    }
                    cx.notify(); return;
                }
                _ => {}
            }
        }
        if !ctrl && !alt && !modal_open && !self.calibrating() && !self.selected.is_empty() && matches!(self.page, Page::Quick | Page::Actuation | Page::Rapid) {
            let step_dir = match (key, ch) {
                ("[" | "-", _) | (_, Some('[' | '-')) => Some(-1.0f32),
                ("]" | "=", _) | (_, Some(']' | '=')) => Some(1.0f32),
                _ => None,
            };
            if let Some(dir) = step_dir {
                if self.conn.usb_mode == UsbMode::CustomLibhmk {
                    self.libhmk_step_field(if self.page == Page::Rapid { LibhmkField::RtDown } else { LibhmkField::Actuation }, dir, cx);
                } else {
                    self.step_field(if self.page == Page::Rapid { Field::RtPress } else { Field::Actuation }, dir);
                }
                cx.notify(); return;
            }
        }
        match (ctrl, shift, key) {
            (true, false, "z") if !modal_open && !self.calibrating() => {
                if self.conn.usb_mode == UsbMode::CustomLibhmk { self.libhmk_undo(); } else { self.undo(); }
            }
            (true, _, "y") | (true, true, "z") if !modal_open && !self.calibrating() => {
                if self.conn.usb_mode == UsbMode::CustomLibhmk { self.libhmk_redo(); } else { self.redo(); }
            }
            (true, false, "s") if !modal_open && !self.calibrating() && self.conn.usb_mode == UsbMode::CustomLibhmk => self.libhmk_save(cx),
            (true, false, "a") if !modal_open && !self.calibrating() && self.page.has_keyboard() => self.select_all(),
            (false, _, "escape") => {
                self.compact_tooltip = None;
                if self.light_menu.is_some() || self.libhmk_preset_menu_open || self.profile_menu_open {
                    self.light_menu = None;
                    self.libhmk_preset_menu_open = false;
                    self.profile_menu_open = false;
                } else if self.help_pinned.is_some() { self.help_pinned = None; }
                else if self.sidebar_overlay { self.sidebar_overlay = false; }
                else if self.dialog.is_some() { self.dialog = None; self.fw_confirm = None; }
                else if self.libhmk_adv_editing { self.libhmk_adv_editing = false; self.libhmk_adv_edit_slot = None; }
                else if self.adv_editor.is_some() { self.adv_editor = None; self.adv_key_search.clear(); self.adv_key_search_active = false; }
                else if self.profile_icon_picker_open { self.profile_icon_picker_open = false; }
                else if self.backup_confirm.is_some() { self.backup_confirm = None; }
                else if self.libhmk_confirm_action.is_some() { self.libhmk_confirm_action = None; }
                else if self.libhmk_clear_drag() {}
                else if !self.selected.is_empty() { self.clear_selection(); }
                else if self.focus_area.is_some() { self.focus_area = None; }
                else { self.clear_selection(); }
            }
            _ => return,
        }
        cx.notify();
    }

    fn commit_all_popups_and_edits(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = self.help_pinned.take().is_some()
            | self.light_menu.take().is_some()
            | std::mem::take(&mut self.libhmk_preset_menu_open)
            | std::mem::take(&mut self.remap_search_active)
            | std::mem::take(&mut self.adv_key_search_active)
            | self.libhmk_confirm_action.take().is_some()
            | self.backup_confirm.take().is_some()
            | std::mem::take(&mut self.libhmk_remap_search_active)
            | std::mem::take(&mut self.profile_icon_picker_open)
            | std::mem::take(&mut self.profile_menu_open)
            | self.compact_tooltip.take().is_some()
            | self.focus_area.take().is_some();
        if self.macro_delay_edit.is_some() { self.commit_macro_delay_edit(cx); changed = true; }
        if self.editing.is_some() { self.commit_editing(); changed = true; }
        if self.hex_editing.is_some() { self.commit_hex_editing(); changed = true; }
        if self.rgb_editing.is_some() { self.commit_rgb_editing(); changed = true; }
        if self.accent_hex_editing.is_some() { self.commit_accent_hex_editing(); changed = true; }
        if self.libhmk_num_editing.is_some() { self.commit_libhmk_num_editing(cx); changed = true; }
        if self.libhmk_hex_editing.is_some() { self.commit_libhmk_hex_editing(cx); changed = true; }
        if self.libhmk_rgb_editing.is_some() { self.commit_libhmk_rgb_editing(cx); changed = true; }
        if self.profile_editing.is_some() { self.commit_profile_rename(); changed = true; }
        changed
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
        if fx::hover_animating() { window.request_animation_frame(); }
        pages::root(self, cx, f32::from(size.width), f32::from(size.height))
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.commit_all_popups_and_edits(cx) { cx.notify(); }
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.on_key(e, cx)))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let left = e.pressed_button == Some(MouseButton::Left);
                if this.slider.is_some() {
                    if left { this.slider_from_mouse(e.position); } else { this.end_drags(cx); }
                    cx.notify();
                } else if this.color_drag.is_some() {
                    if left { this.color_from_mouse(e.position); } else { this.end_drags(cx); }
                    cx.notify();
                } else if this.libhmk_slider.is_some() {
                    if left { this.libhmk_slider_from_mouse(e.position); } else { this.end_drags(cx); }
                    cx.notify();
                } else if this.libhmk_color_drag.is_some() {
                    if left { this.libhmk_color_from_mouse(e.position); } else { this.end_drags(cx); }
                    cx.notify();
                } else if this.libhmk_drag_payload.is_some()
                    && ((left && this.libhmk_update_drag(e.position)) || (!left && this.libhmk_clear_drag()))
                {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.end_drags(cx) { cx.notify(); }
            }))
    }
}

#[cfg(windows)]
fn pick_firmware_bin_file(dialog_title: &str) -> Option<PathBuf> {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32, hwnd_owner: *mut c_void, h_instance: *mut c_void,
        lpstr_filter: *const u16, lpstr_custom_filter: *mut u16, n_max_cust_filter: u32,
        n_filter_index: u32, lpstr_file: *mut u16, n_max_file: u32,
        lpstr_file_title: *mut u16, n_max_file_title: u32, lpstr_initial_dir: *const u16,
        lpstr_title: *const u16, flags: u32, n_file_offset: u16, n_file_extension: u16,
        lpstr_def_ext: *const u16, l_cust_data: isize, lpfn_hook: *const c_void,
        lp_template_name: *const u16, pv_reserved: *mut c_void, dw_reserved: u32, flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    unsafe extern "system" { fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32; }

    let filter: Vec<u16> = "Firmware Images (*.bin)\0*.bin\0All Files (*.*)\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = dialog_title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut file_buf = vec![0u16; 1024];
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(), h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(), lpstr_custom_filter: std::ptr::null_mut(), n_max_cust_filter: 0,
        n_filter_index: 1, lpstr_file: file_buf.as_mut_ptr(), n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(), n_max_file_title: 0, lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(), flags: 0x0000_1808, // FILEMUSTEXIST | PATHMUSTEXIST | NOCHANGEDIR
        n_file_offset: 0, n_file_extension: 0, lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0, lpfn_hook: std::ptr::null(), lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(), dw_reserved: 0, flags_ex: 0,
    };
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 { return None; }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    (len > 0).then(|| PathBuf::from(OsString::from_wide(&file_buf[..len])))
}

#[cfg(not(windows))]
fn pick_firmware_bin_file(_dialog_title: &str) -> Option<PathBuf> { None }

#[cfg(windows)]
mod single_instance {
    use std::ffi::c_void;
    const ERROR_ALREADY_EXISTS: u32 = 183;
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
        fn SetProcessDpiAwarenessContext(value: *mut c_void) -> i32;
    }

    pub fn enable_per_monitor_dpi_v2() {
        // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = (DPI_AWARENESS_CONTEXT)-4
        unsafe {
            SetProcessDpiAwarenessContext((-4isize) as *mut c_void);
        }
    }
    fn to_wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

    pub struct Guard(*mut c_void);
    impl Guard {
        pub fn acquire(mutex_name: &str, window_title: &str) -> Option<Self> {
            let wide_mutex = to_wide(mutex_name);
            unsafe {
                let handle = CreateMutexW(std::ptr::null(), 0, wide_mutex.as_ptr());
                if handle.is_null() { return Some(Self(std::ptr::null_mut())); }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(handle);
                    let hwnd = FindWindowW(std::ptr::null(), to_wide(window_title).as_ptr());
                    if !hwnd.is_null() {
                        ShowWindow(hwnd, if IsIconic(hwnd) != 0 { 9 } else { 5 });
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
            if !self.0.is_null() { unsafe { CloseHandle(self.0); } }
        }
    }
}

fn main() {
    #[cfg(windows)]
    single_instance::enable_per_monitor_dpi_v2();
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
        "rs" => Some(0), "socd" => Some(1), "dks" => Some(2), "mt" => Some(3), "tgl" => Some(4), _ => None,
    });

    Application::new().with_assets(assets::Assets).run(move |cx: &mut App| {
        cx.on_window_closed(|cx| if cx.windows().is_empty() { cx.quit(); }).detach();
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
                    let mut app = Leiifa::new(cx, LaunchOpts { page, preselect: preselect.clone(), white, preview_cal, init_layer, init_macros, init_adv });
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
