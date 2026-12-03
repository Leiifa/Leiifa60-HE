/**
 * Data types, section metadata, and safety constants for Lean Stock HE 1.01 (`373B:1122`).
 *
 * Schema matches `d:\Madlions\src\backup.rs`, `src\proto.rs`, `src\switches.rs`,
 * and desktop `backups/*.json` files 100%.
 */

export const STOCK_ROWS = 5;
export const STOCK_COLS = 14;
export const STOCK_KEYS = STOCK_ROWS * STOCK_COLS; // 70 matrix slots
export const STOCK_LAYERS = 4;

/**
 * All 9 empty matrix positions on MAD60 HE V2 (61 physical keys + 9 empty = 70).
 * Slot `(2, 12)` (flat index 40) is used as spare storage (`borrowLayout`) by the
 * official driver and MUST always be preserved untouched during selective restore.
 */
export const STOCK_EMPTY_POSITIONS: ReadonlyArray<readonly [number, number]> = [
  [2, 12],
  [3, 0],
  [3, 2],
  [4, 3],
  [4, 4],
  [4, 5],
  [4, 7],
  [4, 8],
  [4, 13],
];

export const STOCK_EMPTY_INDEX_SET: ReadonlySet<number> = new Set(
  STOCK_EMPTY_POSITIONS.map(([r, c]) => r * STOCK_COLS + c),
);

/** Flat matrix index for `(row, col)` in the 5×14 Stock HE 1.01 matrix. */
export function stockKeyIndex(row: number, col: number): number {
  return row * STOCK_COLS + col;
}

/** True if `(row, col)` is one of the 61 physical switches (excludes `(2, 12)` and the other 8 empty slots). */
export function isPhysicalStockSlot(row: number, col: number): boolean {
  if (row < 0 || row >= STOCK_ROWS || col < 0 || col >= STOCK_COLS) return false;
  return !STOCK_EMPTY_INDEX_SET.has(row * STOCK_COLS + col);
}

/**
 * Switch types 10 and 11 are HARD-BLOCKED on Stock HE 1.01:
 * `switch_vtable_init` (`0x08015E0C`) leaves slots 10 and 11 as NULL pointers,
 * making any key assigned type 10 or 11 read 0.00 mm permanently (dead key).
 */
export const BLOCKED_STOCK_SWITCH_TYPES: ReadonlySet<number> = new Set([10, 11]);

export interface StockSwitchTypeInfo {
  id: number;
  name: string;
  plainName: string;
  travelMax: number;
  rtMax: number;
  blockedOnHe101: boolean;
}

export const STOCK_SWITCH_TYPES: ReadonlyArray<StockSwitchTypeInfo> = [
  { id: 3, name: '磁玉 (Ciyu)', plainName: 'Magnetic Jade', travelMax: 3.4, rtMax: 3.41, blockedOnHe101: false },
  { id: 4, name: '万磁 (Wanci)', plainName: 'Factory switch', travelMax: 3.5, rtMax: 3.51, blockedOnHe101: false },
  { id: 5, name: '禾金磁珀 (Hejin Magnetic Amber)', plainName: 'Hejin Magnetic Amber', travelMax: 4.0, rtMax: 4.01, blockedOnHe101: false },
  { id: 6, name: '禾金磁珀PRO (Hejin Magnetic Amber Pro)', plainName: 'Hejin Magnetic Amber Pro', travelMax: 3.5, rtMax: 3.51, blockedOnHe101: false },
  { id: 7, name: 'TTC 天王电竞 (TTC eSports)', plainName: 'TTC eSports', travelMax: 3.4, rtMax: 3.41, blockedOnHe101: false },
  { id: 8, name: 'HUANO 欧米茄 (Huano Omega)', plainName: 'Huano Omega', travelMax: 3.5, rtMax: 3.51, blockedOnHe101: false },
  { id: 9, name: '凯华磁神 (Kailh magnetic)', plainName: 'Kailh Magnetic', travelMax: 3.4, rtMax: 3.41, blockedOnHe101: false },
  { id: 10, name: '禾金矮轴 (Hejin low-profile)', plainName: 'Hejin low-profile', travelMax: 3.3, rtMax: 3.31, blockedOnHe101: true },
  { id: 11, name: '佳达隆矮轴 (Gateron low-profile)', plainName: 'Gateron low-profile', travelMax: 3.3, rtMax: 3.31, blockedOnHe101: true },
];

export const VALID_WRITABLE_SWITCH_TYPES: ReadonlySet<number> = new Set(
  STOCK_SWITCH_TYPES.filter((s) => !s.blockedOnHe101).map((s) => s.id),
);

/** Keycodes that reboot to bootloader (`0x7C00`) or wipe settings (`0x7C03`) — refused on keymap writes. */
export const BLOCKED_STOCK_KEYCODES: ReadonlySet<number> = new Set([0x7c00, 0x7c03]);

// ---------------------------------------------------------------------------
// Backup JSON schema (exact 1:1 match with `src/backup.rs` & `backups/*.json`)
// ---------------------------------------------------------------------------

export interface StockRtEntry {
  on: boolean;
  press: number;
  release: number;
}

export interface StockDeadzone {
  top: number;
  bottom: number;
}

export interface StockKeyboardFeatures {
  rgb_area: number;
  wasd_swap: boolean;
  mac_mode: boolean;
  win_lock: boolean;
  nkro: boolean;
}

export type StockLightingEffect =
  | 'off'
  | 'custom'
  | 'solid'
  | 'focus'
  | 'gradient_up_down'
  | 'gradient_left_right'
  | 'breathing'
  | 'band_white'
  | 'band_bright'
  | 'pinwheel_white'
  | 'spiral_white'
  | 'rainbow_cycle'
  | 'rainbow_pinwheel'
  | 'rainbow_pinwheels'
  | 'christmas'
  | 'hue_breathing'
  | 'hue_wave'
  | 'digital_rain'
  | 'reactive'
  | 'reactive_cross'
  | 'fingertip_rainbow'
  | { other: number };

export interface StockLightInfo {
  effect: StockLightingEffect;
  speed: number;
  /** Hex string `"#rrggbb"` matching serde `Rgb` representation in `lighting.rs`. */
  color: string;
  brightness: number;
}

export interface StockCustomColors {
  /** 5 rows × 14 cols of `"#rrggbb"` hex strings. */
  rows: string[][];
}

export interface StockLighting {
  light_info: StockLightInfo;
  custom_colors: StockCustomColors;
}

/** Rust `serde` enum serialization of `keymap::MacroAction`. */
export type StockMacroAction =
  | { Tap: number }
  | { Down: number }
  | { Up: number }
  | { Delay: number }
  | { ExtTap: number }
  | { ExtDown: number }
  | { ExtUp: number }
  | { Char: number };

export interface StockDksBinding {
  keycode: number;
  status: number;
}

export interface StockDks {
  bindings: [StockDksBinding, StockDksBinding, StockDksBinding, StockDksBinding];
}

export interface StockTapDance {
  tap: number;
  hold: number;
  timer_ms: number;
}

export type StockPairMode =
  | 'none'
  | 'rappy_snappy'
  | 'socd_last_input'
  | 'socd_key1_wins'
  | 'socd_key2_wins'
  | 'socd_neutral'
  | 'oks';

export interface StockKeyPair {
  mode: StockPairMode;
  travel_mm: number;
  follow_global: boolean;
  rapid_trigger: boolean;
  key1: [number, number];
  key2: [number, number];
  layer: number;
}

/**
 * Full Stock HE 1.01 backup JSON (`stock-default.json`),
 * 100% compatible with desktop `madctl` / `leiifa60-he` `backups/*.json`.
 */
export interface StockBackupJson {
  device: string;
  he_version: string;
  switch_types: number[];
  actuation: number[];
  rt: StockRtEntry[];
  deadzone: StockDeadzone;
  keymap: number[][];
  competitive_mode?: boolean | null;
  false_touch_prevention?: boolean | null;
  features?: StockKeyboardFeatures | null;
  lighting?: StockLighting | null;
  macros?: StockMacroAction[][] | null;
  dks?: Array<[number, StockDks]> | null;
  tap_dance?: Array<[number, StockTapDance]> | null;
  key_pairs?: StockKeyPair[] | null;
}

// ---------------------------------------------------------------------------
// Selective Import Section Metadata
// ---------------------------------------------------------------------------

export type StockImportSectionId =
  | 'actuation'
  | 'rapidTrigger'
  | 'deadzone'
  | 'switchTypes'
  | 'backlight'
  | 'keymap'
  | 'macros'
  | 'advancedKeys'
  | 'switches';

export interface StockSectionMeta {
  id: StockImportSectionId;
  label: string;
  description: string;
  /** Hardware-verified sections are checked by default and read back after writing. */
  hardwareVerified: boolean;
  defaultSelected: boolean;
  readBackVerified: boolean;
}

export const STOCK_IMPORT_SECTIONS: ReadonlyArray<StockSectionMeta> = [
  {
    id: 'actuation',
    label: 'Actuation',
    description: 'Per-key actuation point (0.10–3.50 mm), preserving empty slot (2,12).',
    hardwareVerified: true,
    defaultSelected: true,
    readBackVerified: true,
  },
  {
    id: 'rapidTrigger',
    label: 'Rapid Trigger',
    description: 'Per-key RT enable, press, and release distances, preserving empty slot (2,12).',
    hardwareVerified: true,
    defaultSelected: true,
    readBackVerified: true,
  },
  {
    id: 'deadzone',
    label: 'Deadzone',
    description: 'Global top and bottom deadzone (0.00–1.00 mm).',
    hardwareVerified: true,
    defaultSelected: true,
    readBackVerified: true,
  },
  {
    id: 'switchTypes',
    label: 'Switch Types',
    description: 'Per-key switch curve IDs (3–9 only; types 10 & 11 hard-blocked, slot (2,12) preserved).',
    hardwareVerified: true,
    defaultSelected: true,
    readBackVerified: true,
  },
  {
    id: 'backlight',
    label: 'Backlight',
    description: 'Global lighting effect, speed, colour, brightness, and custom per-key RGB matrix.',
    hardwareVerified: true,
    defaultSelected: true,
    readBackVerified: true,
  },
  {
    id: 'keymap',
    label: 'Keymap',
    description: '4-layer VIA keymap bindings (opt-in; skips empty slots & blocks 0x7C00/0x7C03).',
    hardwareVerified: false,
    defaultSelected: false,
    readBackVerified: false,
  },
  {
    id: 'macros',
    label: 'Macros',
    description: 'Onboard VIA macro buffer (opt-in; read-only tested).',
    hardwareVerified: false,
    defaultSelected: false,
    readBackVerified: false,
  },
  {
    id: 'advancedKeys',
    label: 'Advanced Keys',
    description: 'DKS, Tap-Dance (MT/TGL), and RS/SOCD key pairs (opt-in; read-only tested).',
    hardwareVerified: false,
    defaultSelected: false,
    readBackVerified: false,
  },
  {
    id: 'switches',
    label: 'Feature Switches',
    description: 'Competitive mode, false-touch prevention, WASD swap, Mac mode, Win lock, NKRO (opt-in).',
    hardwareVerified: false,
    defaultSelected: false,
    readBackVerified: false,
  },
];

export const DEFAULT_STOCK_IMPORT_SECTIONS: ReadonlyArray<StockImportSectionId> =
  STOCK_IMPORT_SECTIONS.filter((s) => s.defaultSelected).map((s) => s.id);

export interface StockProgress {
  step: string;
  current: number;
  total: number;
  percent: number;
}

export interface StockBackupValidationResult {
  ok: boolean;
  errors: string[];
  warnings: string[];
  /** Number of physical keys containing blocked switch types 10 or 11 (will be skipped on import). */
  blockedSwitchTypeCount: number;
  backup: StockBackupJson | null;
}

export interface StockImportResult {
  ok: boolean;
  appliedSections: StockImportSectionId[];
  skippedSections: StockImportSectionId[];
  verifiedSections: StockImportSectionId[];
  warnings: string[];
  errors: string[];
  /** Physical keys whose switch type was blocked (10/11) and skipped. */
  blockedSwitchKeys: Array<{ row: number; col: number; switchType: number }>;
}
