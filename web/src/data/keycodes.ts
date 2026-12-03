import type { IconName } from '../components/Icon';
import { KEY_COUNT } from '../layout/keys61';

/**
 * Complete safe `libhmk` 8-bit keycode catalog, search helpers, DOM KeyboardEvent.code
 * mapping, desktop Remap Presets, and Analog Gamepad button catalog.
 *
 * Mirrors `d:\Madlions\src\libhmk.rs` (`KEYCODE_GROUPS`, `kc_name`, `GAMEPAD_BUTTONS`),
 * `d:\Madlions\src\bin\leiifa60-he\libhmk_ui.rs` (`build_remap_preset`, `keycode_svg_icon`,
 * `libhmk_kc_tags`), and `d:\Madlions\src\bin\leiifa60-he\remap.rs`.
 *
 * Safety invariant: `SP_BOOT` (`0xD4`) is NEVER included in `KEYCODES` so a user cannot
 * accidentally bind a key that reboots the keyboard into bootloader mode.
 */

export const KC_NONE = 0x00;
export const KC_TRANSPARENT = 0x01;
export const KC_FN_L0 = 0xc0;
export const KC_SP_BOOT = 0xd4;

/** Keycodes intentionally excluded from the picker (would jump to bootloader). */
export const BLOCKED_LIBHMK_KEYCODES = [KC_SP_BOOT] as const;

export function isBlockedLibhmkKeycode(code: number): boolean {
  return (BLOCKED_LIBHMK_KEYCODES as readonly number[]).includes(code);
}

export type KeycodeCategory =
  | 'Basic'
  | 'Modifiers'
  | 'Navigation'
  | 'Function'
  | 'Media'
  | 'Mouse'
  | 'Layer'
  | 'Macro'
  | 'Special';

export const KEYCODE_CATEGORIES: readonly KeycodeCategory[] = [
  'Basic',
  'Modifiers',
  'Navigation',
  'Function',
  'Media',
  'Mouse',
  'Layer',
  'Macro',
  'Special',
] as const;

export interface KeycodeEntry {
  /** 8-bit `libhmk` wire keycode (`0x00..0xFF`). */
  readonly code: number;
  /** Plain-English descriptive label. */
  readonly label: string;
  /** Compact keycap legend (matches `libhmk::kc_name`). */
  readonly shortLabel: string;
  readonly category: KeycodeCategory;
  readonly tags: readonly string[];
  readonly icon?: IconName;
  readonly symbol?: string;
  /** True when valid inside a `libhmk` 128-node macro step. */
  readonly macroAllowed: boolean;
}

const entry = (
  code: number,
  label: string,
  shortLabel: string,
  category: KeycodeCategory,
  tags: string,
  opts?: { icon?: IconName; symbol?: string; macroAllowed?: boolean },
): KeycodeEntry => ({
  code,
  label,
  shortLabel,
  category,
  tags: tags.trim() ? tags.trim().toLowerCase().split(/\s+/) : [],
  icon: opts?.icon,
  symbol: opts?.symbol,
  macroAllowed:
    opts?.macroAllowed ??
    (category === 'Basic' ||
      category === 'Modifiers' ||
      category === 'Navigation' ||
      category === 'Function' ||
      category === 'Media' ||
      category === 'Mouse'),
});

/** Every safe `libhmk` keycode grouped cleanly for Remap, Macros, and Advanced Key pickers. */
export const KEYCODES: readonly KeycodeEntry[] = [
  // --- Basic: Letters A–Z (0x02..0x1B) ---
  entry(0x02, 'Letter A', 'A', 'Basic', 'a letter alpha'),
  entry(0x03, 'Letter B', 'B', 'Basic', 'b letter alpha'),
  entry(0x04, 'Letter C', 'C', 'Basic', 'c letter alpha'),
  entry(0x05, 'Letter D', 'D', 'Basic', 'd letter alpha'),
  entry(0x06, 'Letter E', 'E', 'Basic', 'e letter alpha'),
  entry(0x07, 'Letter F', 'F', 'Basic', 'f letter alpha'),
  entry(0x08, 'Letter G', 'G', 'Basic', 'g letter alpha'),
  entry(0x09, 'Letter H', 'H', 'Basic', 'h letter alpha'),
  entry(0x0a, 'Letter I', 'I', 'Basic', 'i letter alpha'),
  entry(0x0b, 'Letter J', 'J', 'Basic', 'j letter alpha'),
  entry(0x0c, 'Letter K', 'K', 'Basic', 'k letter alpha'),
  entry(0x0d, 'Letter L', 'L', 'Basic', 'l letter alpha'),
  entry(0x0e, 'Letter M', 'M', 'Basic', 'm letter alpha'),
  entry(0x0f, 'Letter N', 'N', 'Basic', 'n letter alpha'),
  entry(0x10, 'Letter O', 'O', 'Basic', 'o letter alpha'),
  entry(0x11, 'Letter P', 'P', 'Basic', 'p letter alpha'),
  entry(0x12, 'Letter Q', 'Q', 'Basic', 'q letter alpha'),
  entry(0x13, 'Letter R', 'R', 'Basic', 'r letter alpha'),
  entry(0x14, 'Letter S', 'S', 'Basic', 's letter alpha'),
  entry(0x15, 'Letter T', 'T', 'Basic', 't letter alpha'),
  entry(0x16, 'Letter U', 'U', 'Basic', 'u letter alpha'),
  entry(0x17, 'Letter V', 'V', 'Basic', 'v letter alpha'),
  entry(0x18, 'Letter W', 'W', 'Basic', 'w letter alpha'),
  entry(0x19, 'Letter X', 'X', 'Basic', 'x letter alpha'),
  entry(0x1a, 'Letter Y', 'Y', 'Basic', 'y letter alpha'),
  entry(0x1b, 'Letter Z', 'Z', 'Basic', 'z letter alpha'),

  // --- Basic: Numbers 1–0 (0x1C..0x25) ---
  entry(0x1c, 'Number 1', '1', 'Basic', '1 ! one number digit'),
  entry(0x1d, 'Number 2', '2', 'Basic', '2 @ two number digit'),
  entry(0x1e, 'Number 3', '3', 'Basic', '3 # three number digit'),
  entry(0x1f, 'Number 4', '4', 'Basic', '4 $ four number digit'),
  entry(0x20, 'Number 5', '5', 'Basic', '5 % five number digit'),
  entry(0x21, 'Number 6', '6', 'Basic', '6 ^ six number digit'),
  entry(0x22, 'Number 7', '7', 'Basic', '7 & seven number digit'),
  entry(0x23, 'Number 8', '8', 'Basic', '8 * eight number digit'),
  entry(0x24, 'Number 9', '9', 'Basic', '9 ( nine number digit'),
  entry(0x25, 'Number 0', '0', 'Basic', '0 ) zero number digit'),

  // --- Basic: Core & Punctuation ---
  entry(0x27, 'Escape', 'Esc', 'Basic', 'esc escape cancel'),
  entry(0x29, 'Tab', 'Tab', 'Basic', 'tab indent', { symbol: '⇥' }),
  entry(0x37, 'Caps Lock', 'Caps', 'Basic', 'caps lock capslock', { symbol: '⇪' }),
  entry(0x2a, 'Spacebar', 'Space', 'Basic', 'space spacebar'),
  entry(0x26, 'Enter', 'Enter', 'Basic', 'enter return', { symbol: '↵' }),
  entry(0x28, 'Backspace', 'Bksp', 'Basic', 'backspace bksp delete', { symbol: '⌫' }),
  entry(0x33, 'Grave / Tilde', '`', 'Basic', '` ~ grave tilde backtick'),
  entry(0x2b, 'Minus / Underscore', '-', 'Basic', '- _ minus dash underscore'),
  entry(0x2c, 'Equal / Plus', '=', 'Basic', '= + equal plus'),
  entry(0x2d, 'Left Bracket', '[', 'Basic', '[ { left bracket brace'),
  entry(0x2e, 'Right Bracket', ']', 'Basic', '] } right bracket brace'),
  entry(0x2f, 'Backslash / Pipe', '\\', 'Basic', '\\ | backslash pipe'),
  entry(0x31, 'Semicolon / Colon', ';', 'Basic', '; : semicolon colon'),
  entry(0x32, 'Quote / Apostrophe', "'", 'Basic', '\' " quote apostrophe'),
  entry(0x34, 'Comma / Less Than', ',', 'Basic', ', < comma'),
  entry(0x35, 'Period / Greater Than', '.', 'Basic', '. > period dot'),
  entry(0x36, 'Slash / Question', '/', 'Basic', '/ ? slash question'),

  // --- Modifiers (0x7B..0x82) ---
  entry(0x7b, 'Left Ctrl', 'L-Ctrl', 'Modifiers', 'left control ctrl lctrl modifier'),
  entry(0x7c, 'Left Shift', 'L-Shift', 'Modifiers', 'left shift lshift modifier', { symbol: '⇧' }),
  entry(0x7d, 'Left Alt', 'L-Alt', 'Modifiers', 'left alt option lalt modifier'),
  entry(0x7e, 'Left Win / Command', 'L-Win', 'Modifiers', 'left win windows super gui command meta lwin modifier', {
    symbol: '⌘',
  }),
  entry(0x7f, 'Right Ctrl', 'R-Ctrl', 'Modifiers', 'right control ctrl rctrl modifier'),
  entry(0x80, 'Right Shift', 'R-Shift', 'Modifiers', 'right shift rshift modifier', { symbol: '⇧' }),
  entry(0x81, 'Right Alt', 'R-Alt', 'Modifiers', 'right alt option ralt modifier'),
  entry(0x82, 'Right Win / Command', 'R-Win', 'Modifiers', 'right win windows super gui command meta rwin modifier', {
    symbol: '⌘',
  }),

  // --- Navigation ---
  entry(0x50, 'Arrow Up', 'Up', 'Navigation', 'up arrow direction north', { icon: 'key-arrow-up' }),
  entry(0x4f, 'Arrow Down', 'Down', 'Navigation', 'down arrow direction south', { icon: 'key-arrow-down' }),
  entry(0x4e, 'Arrow Left', 'Left', 'Navigation', 'left arrow direction west', { icon: 'key-arrow-left' }),
  entry(0x4d, 'Arrow Right', 'Right', 'Navigation', 'right arrow direction east', { icon: 'key-arrow-right' }),
  entry(0x4a, 'Delete', 'Del', 'Navigation', 'delete del forward'),
  entry(0x47, 'Insert', 'Ins', 'Navigation', 'insert ins'),
  entry(0x48, 'Home', 'Home', 'Navigation', 'home start'),
  entry(0x4b, 'End', 'End', 'Navigation', 'end finish'),
  entry(0x49, 'Page Up', 'PgUp', 'Navigation', 'page up pgup scroll'),
  entry(0x4c, 'Page Down', 'PgDn', 'Navigation', 'page down pgdn scroll'),
  entry(0x44, 'Print Screen', 'PrtSc', 'Navigation', 'print screen screenshot prtsc'),
  entry(0x63, 'Context Menu', 'Menu', 'Navigation', 'menu context app'),

  // --- Function F1–F12 (0x38..0x43) ---
  entry(0x38, 'Function F1', 'F1', 'Function', 'f1 function'),
  entry(0x39, 'Function F2', 'F2', 'Function', 'f2 function'),
  entry(0x3a, 'Function F3', 'F3', 'Function', 'f3 function'),
  entry(0x3b, 'Function F4', 'F4', 'Function', 'f4 function'),
  entry(0x3c, 'Function F5', 'F5', 'Function', 'f5 function'),
  entry(0x3d, 'Function F6', 'F6', 'Function', 'f6 function'),
  entry(0x3e, 'Function F7', 'F7', 'Function', 'f7 function'),
  entry(0x3f, 'Function F8', 'F8', 'Function', 'f8 function'),
  entry(0x40, 'Function F9', 'F9', 'Function', 'f9 function'),
  entry(0x41, 'Function F10', 'F10', 'Function', 'f10 function'),
  entry(0x42, 'Function F11', 'F11', 'Function', 'f11 function'),
  entry(0x43, 'Function F12', 'F12', 'Function', 'f12 function'),

  // --- Media & Display ---
  entry(0x8c, 'Play / Pause', 'Play/Pause', 'Media', 'play pause media audio music', { icon: 'key-media-play' }),
  entry(0x89, 'Next Track', 'Next', 'Media', 'next track skip media audio music', { icon: 'key-media-next' }),
  entry(0x8a, 'Previous Track', 'Prev', 'Media', 'previous prev track back media audio music', { icon: 'key-media-prev' }),
  entry(0x8b, 'Stop Media', 'Stop', 'Media', 'stop playback media audio', { icon: 'key-media-stop' }),
  entry(0x86, 'Mute Audio', 'Mute', 'Media', 'mute volume audio sound', { icon: 'key-vol-mute' }),
  entry(0x87, 'Volume Up', 'Vol+', 'Media', 'volume up louder audio sound', { icon: 'key-vol-up' }),
  entry(0x88, 'Volume Down', 'Vol-', 'Media', 'volume down quieter audio sound', { icon: 'key-vol-down' }),
  entry(0x97, 'Brightness Up', 'Bright+', 'Media', 'brightness up screen display brighter', { icon: 'key-bright-up' }),
  entry(0x98, 'Brightness Down', 'Bright-', 'Media', 'brightness down screen display dimmer', { icon: 'key-bright-down' }),

  // --- Mouse Buttons ---
  entry(0x9b, 'Mouse Left Click', 'Mouse 1', 'Mouse', 'mouse 1 left click lmb button', { icon: 'key-mouse-l' }),
  entry(0x9c, 'Mouse Right Click', 'Mouse 2', 'Mouse', 'mouse 2 right click rmb button', { icon: 'key-mouse-r' }),
  entry(0x9d, 'Mouse Middle Click', 'Mouse 3', 'Mouse', 'mouse 3 middle click mmb button', { icon: 'key-mouse-m' }),
  entry(0x9e, 'Mouse Back (Btn 4)', 'Mouse 4', 'Mouse', 'mouse 4 back button', { icon: 'key-mouse-4' }),
  entry(0x9f, 'Mouse Forward (Btn 5)', 'Mouse 5', 'Mouse', 'mouse 5 forward button', { icon: 'key-mouse-5' }),

  // --- Layer Controls ---
  entry(0xc1, 'Momentary Fn Layer 1', 'Fn L1', 'Layer', 'fn layer 1 momentary hold', { macroAllowed: false }),
  entry(0xc2, 'Momentary Fn Layer 2', 'Fn L2', 'Layer', 'fn layer 2 momentary hold', { macroAllowed: false }),
  entry(0xc3, 'Momentary Fn Layer 3', 'Fn L3', 'Layer', 'fn layer 3 momentary hold', { macroAllowed: false }),
  entry(0xd1, 'Layer Lock', 'Layer Lock', 'Layer', 'layer lock toggle fn', { macroAllowed: false }),

  // --- Special, Profiles & Fallthrough ---
  entry(0x01, 'Transparent (Fall Through)', 'Trans', 'Special', 'transparent inherit fallthrough clear pass', {
    symbol: '▽',
    macroAllowed: false,
  }),
  entry(0x00, 'Disabled (None)', 'None', 'Special', 'none disable empty noop block', {
    symbol: '⊘',
    macroAllowed: false,
  }),
  entry(0xc8, 'Switch to Profile 1', 'Prof 1', 'Special', 'profile 1 p1 switch', { macroAllowed: false }),
  entry(0xc9, 'Switch to Profile 2', 'Prof 2', 'Special', 'profile 2 p2 switch', { macroAllowed: false }),
  entry(0xca, 'Switch to Profile 3', 'Prof 3', 'Special', 'profile 3 p3 switch', { macroAllowed: false }),
  entry(0xcb, 'Switch to Profile 4', 'Prof 4', 'Special', 'profile 4 p4 switch', { macroAllowed: false }),
  entry(0xd2, 'Profile Swap', 'Prof Swap', 'Special', 'profile swap toggle previous', { macroAllowed: false }),
  entry(0xd3, 'Next Profile', 'Prof Next', 'Special', 'profile next cycle', { macroAllowed: false }),
  entry(0xd0, 'Key Lock', 'Key Lock', 'Special', 'key lock hold latch', { macroAllowed: false }),
] as const;

export const KEYCODE_BY_CODE: ReadonlyMap<number, KeycodeEntry> = new Map(
  KEYCODES.map((item) => [item.code, item]),
);

/**
 * Format an 8-bit `libhmk` keycode into a clean legend or display string.
 * Matches `libhmk::kc_name` and `remap::keycap_label`.
 */
export function formatKeycode(
  code: number,
  options?: { compact?: boolean; wide?: boolean },
): string {
  if (code === KC_TRANSPARENT) {
    return options?.compact ? '▽' : 'Trans';
  }
  if (code === KC_NONE) {
    return 'None';
  }
  if (code === KC_FN_L0) {
    return 'Fn L0';
  }
  if (code === KC_SP_BOOT) {
    return 'Boot (Blocked)';
  }
  if (options?.wide) {
    if (code === 0x28) return 'Backspace';
    if (code === 0x2a) return 'Spacebar';
  }
  const found = KEYCODE_BY_CODE.get(code);
  if (found) {
    return found.shortLabel;
  }
  return `0x${(code & 0xff).toString(16).toUpperCase().padStart(2, '0')}`;
}

/**
 * Case-insensitive search across shortLabel, label, category, tags, and hex code (`0x..`).
 */
export function searchKeycodes(
  query: string,
  category: KeycodeCategory | 'All' = 'All',
  options?: { macroOnly?: boolean },
): KeycodeEntry[] {
  const q = query.trim().toLowerCase();
  return KEYCODES.filter((item) => {
    if (category !== 'All' && item.category !== category) return false;
    if (options?.macroOnly && !item.macroAllowed) return false;
    if (!q) return true;
    const hex = `0x${item.code.toString(16).padStart(2, '0')}`;
    return (
      item.shortLabel.toLowerCase().includes(q) ||
      item.label.toLowerCase().includes(q) ||
      item.category.toLowerCase().includes(q) ||
      hex.includes(q) ||
      item.tags.some((t) => t.includes(q))
    );
  });
}

// ---------------------------------------------------------------------------
// Desktop Remap Presets (exact mirror of `libhmk_ui.rs::build_remap_preset`)
// ---------------------------------------------------------------------------

export type RemapPresetId = 0 | 1 | 2 | 3 | 4 | 5 | 6;

export interface RemapPresetMeta {
  readonly id: RemapPresetId;
  readonly name: string;
  readonly description: string;
  readonly icon: IconName;
  readonly intendedForFnLayer?: boolean;
}

export const REMAP_PRESETS: readonly RemapPresetMeta[] = [
  { id: 0, name: 'Default', description: 'Standard 60% ANSI QWERTY layout with Fn L1', icon: 'preset-default' },
  {
    id: 1,
    name: 'Function',
    description: 'F1–F12, arrows on WASD/IJKL/bottom-right, Delete, media & Profile Swap',
    icon: 'preset-function',
    intendedForFnLayer: true,
  },
  { id: 2, name: 'Dvorak', description: 'Standard ANSI Dvorak alpha layout', icon: 'preset-dvorak' },
  { id: 3, name: 'Colemak', description: 'Colemak alpha layout with Backspace on Caps Lock', icon: 'preset-colemak' },
  { id: 4, name: 'Workman', description: 'Workman ergonomic alpha layout', icon: 'preset-workman' },
  { id: 5, name: '1337', description: 'Leetspeak digit-substituted alpha layout', icon: 'preset-1337' },
  { id: 6, name: 'ABC', description: 'Alphabetical A–Z key order', icon: 'preset-abc' },
] as const;

/** Exact default Layer 0 (Main Layer) ANSI QWERTY 61-key map in `libhmk` 8-bit keycodes. */
export const DEFAULT_MAIN_KEYMAP: readonly number[] = [
  0x27, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x2b, 0x2c, 0x28,
  0x29, 0x12, 0x18, 0x06, 0x13, 0x15, 0x1a, 0x16, 0x0a, 0x10, 0x11, 0x2d, 0x2e, 0x2f,
  0x37, 0x02, 0x14, 0x05, 0x07, 0x08, 0x09, 0x0b, 0x0c, 0x0d, 0x31, 0x32, 0x26,
  0x7c, 0x1b, 0x19, 0x04, 0x17, 0x03, 0x0f, 0x0e, 0x34, 0x35, 0x36, 0x80,
  0x7b, 0x7e, 0x7d, 0x2a, 0x81, 0x63, 0x7f, 0xc1,
];

export function defaultMainKeycode(keyIndex: number): number {
  return DEFAULT_MAIN_KEYMAP[keyIndex] ?? KC_NONE;
}

/** Build a 61-key `libhmk` layer array matching `libhmk_ui.rs::build_remap_preset`. */
export function buildRemapPreset(id: RemapPresetId): number[] {
  const km = [...DEFAULT_MAIN_KEYMAP];
  if (id === 0) return km;

  if (id === 1) {
    const f = new Array<number>(KEY_COUNT).fill(KC_TRANSPARENT);
    f[0] = 0x33; // Esc -> `
    for (let i = 0; i < 12; i++) {
      f[1 + i] = 0x38 + i; // 1..= -> F1..F12
    }
    const overrides: readonly [number, number][] = [
      [13, 0x4a], [16, 0x50], [29, 0x4e], [30, 0x4f], [31, 0x4d],
      [21, 0x49], [22, 0x50], [23, 0x4c], [24, 0x44],
      [34, 0x48], [35, 0x4e], [36, 0x4f], [37, 0x4d],
      [47, 0x4b], [48, 0x86], [49, 0x88], [50, 0x87],
      [38, 0x8a], [39, 0x8c], [40, 0xd2],
      [52, 0x50], [57, 0x4e], [58, 0x4f], [59, 0x4d],
    ];
    for (const [idx, kc] of overrides) {
      f[idx] = kc;
    }
    return f;
  }

  if (id === 2) {
    // Dvorak
    km[11] = 0x2d;
    km[12] = 0x2e;
    km.splice(15, 12, 0x32, 0x34, 0x35, 0x11, 0x1a, 0x07, 0x08, 0x04, 0x13, 0x0d, 0x36, 0x2c);
    km.splice(29, 11, 0x02, 0x10, 0x06, 0x16, 0x0a, 0x05, 0x09, 0x15, 0x0f, 0x14, 0x2b);
    km.splice(42, 10, 0x31, 0x12, 0x0b, 0x0c, 0x19, 0x03, 0x0e, 0x18, 0x17, 0x1b);
    return km;
  }

  if (id === 3) {
    // Colemak
    km[28] = 0x28;
    km.splice(15, 10, 0x12, 0x18, 0x07, 0x11, 0x08, 0x0b, 0x0d, 0x16, 0x1a, 0x31);
    km.splice(29, 10, 0x02, 0x13, 0x14, 0x15, 0x05, 0x09, 0x0f, 0x06, 0x0a, 0x10);
    km.splice(42, 7, 0x1b, 0x19, 0x04, 0x17, 0x03, 0x0c, 0x0e);
    return km;
  }

  if (id === 4) {
    // Workman
    km.splice(15, 10, 0x12, 0x05, 0x13, 0x18, 0x03, 0x0b, 0x07, 0x16, 0x11, 0x31);
    km.splice(29, 10, 0x02, 0x14, 0x09, 0x15, 0x08, 0x1a, 0x0f, 0x06, 0x10, 0x0a);
    km.splice(42, 7, 0x1b, 0x19, 0x0e, 0x04, 0x17, 0x0c, 0x0d);
    return km;
  }

  if (id === 5) {
    // 1337
    const leet: readonly [number, number][] = [
      [29, 0x1f], [46, 0x23], [17, 0x1e], [33, 0x21], [22, 0x1c],
      [37, 0x1c], [23, 0x25], [30, 0x20], [19, 0x22], [42, 0x1d],
    ];
    for (const [idx, kc] of leet) {
      km[idx] = kc;
    }
    return km;
  }

  // ABC (id === 6)
  const alphaSlots = [
    15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
    29, 30, 31, 32, 33, 34, 35, 36, 37,
    42, 43, 44, 45, 46, 47, 48,
  ];
  alphaSlots.forEach((pos, i) => {
    km[pos] = 0x02 + i;
  });
  return km;
}

// ---------------------------------------------------------------------------
// DOM KeyboardEvent.code -> libhmk 8-bit keycode (for Macro Recorder)
// ---------------------------------------------------------------------------

export const DOM_CODE_TO_LIBHMK_KEYCODE: Readonly<Record<string, number>> = {
  KeyA: 0x02, KeyB: 0x03, KeyC: 0x04, KeyD: 0x05, KeyE: 0x06, KeyF: 0x07, KeyG: 0x08,
  KeyH: 0x09, KeyI: 0x0a, KeyJ: 0x0b, KeyK: 0x0c, KeyL: 0x0d, KeyM: 0x0e, KeyN: 0x0f,
  KeyO: 0x10, KeyP: 0x11, KeyQ: 0x12, KeyR: 0x13, KeyS: 0x14, KeyT: 0x15, KeyU: 0x16,
  KeyV: 0x17, KeyW: 0x18, KeyX: 0x19, KeyY: 0x1a, KeyZ: 0x1b,
  Digit1: 0x1c, Digit2: 0x1d, Digit3: 0x1e, Digit4: 0x1f, Digit5: 0x20,
  Digit6: 0x21, Digit7: 0x22, Digit8: 0x23, Digit9: 0x24, Digit0: 0x25,
  Enter: 0x26, Escape: 0x27, Backspace: 0x28, Tab: 0x29, Space: 0x2a,
  Minus: 0x2b, Equal: 0x2c, BracketLeft: 0x2d, BracketRight: 0x2e, Backslash: 0x2f,
  Semicolon: 0x31, Quote: 0x32, Backquote: 0x33, Comma: 0x34, Period: 0x35, Slash: 0x36,
  CapsLock: 0x37,
  F1: 0x38, F2: 0x39, F3: 0x3a, F4: 0x3b, F5: 0x3c, F6: 0x3d,
  F7: 0x3e, F8: 0x3f, F9: 0x40, F10: 0x41, F11: 0x42, F12: 0x43,
  PrintScreen: 0x44, Insert: 0x47, Home: 0x48, PageUp: 0x49, Delete: 0x4a, End: 0x4b, PageDown: 0x4c,
  ArrowRight: 0x4d, ArrowLeft: 0x4e, ArrowDown: 0x4f, ArrowUp: 0x50,
  ContextMenu: 0x63,
  ControlLeft: 0x7b, ShiftLeft: 0x7c, AltLeft: 0x7d, MetaLeft: 0x7e,
  ControlRight: 0x7f, ShiftRight: 0x80, AltRight: 0x81, MetaRight: 0x82,
  AudioVolumeMute: 0x86, AudioVolumeUp: 0x87, AudioVolumeDown: 0x88,
  MediaTrackNext: 0x89, MediaTrackPrevious: 0x8a, MediaStop: 0x8b, MediaPlayPause: 0x8c,
};

export function domCodeToLibhmkKeycode(domCode: string): number | undefined {
  return DOM_CODE_TO_LIBHMK_KEYCODE[domCode];
}

// ---------------------------------------------------------------------------
// Analog Gamepad button catalog (mirrors `libhmk.rs::GAMEPAD_BUTTONS`)
// ---------------------------------------------------------------------------

export type GamepadButtonGroup =
  | 'None'
  | 'Face'
  | 'DPad'
  | 'Shoulder'
  | 'System'
  | 'LeftStick'
  | 'RightStick'
  | 'Trigger';

export interface GamepadButtonOption {
  readonly id: number;
  readonly label: string;
  readonly shortLabel: string;
  readonly group: GamepadButtonGroup;
  readonly isAnalog: boolean;
}

export const GAMEPAD_BUTTON_OPTIONS: readonly GamepadButtonOption[] = [
  { id: 0, label: 'None', shortLabel: '', group: 'None', isAnalog: false },
  { id: 1, label: 'A', shortLabel: 'A', group: 'Face', isAnalog: false },
  { id: 2, label: 'B', shortLabel: 'B', group: 'Face', isAnalog: false },
  { id: 3, label: 'X', shortLabel: 'X', group: 'Face', isAnalog: false },
  { id: 4, label: 'Y', shortLabel: 'Y', group: 'Face', isAnalog: false },
  { id: 5, label: 'D-Up', shortLabel: 'D↑', group: 'DPad', isAnalog: false },
  { id: 6, label: 'D-Down', shortLabel: 'D↓', group: 'DPad', isAnalog: false },
  { id: 7, label: 'D-Left', shortLabel: 'D←', group: 'DPad', isAnalog: false },
  { id: 8, label: 'D-Right', shortLabel: 'D→', group: 'DPad', isAnalog: false },
  { id: 9, label: 'Start', shortLabel: 'Start', group: 'System', isAnalog: false },
  { id: 10, label: 'Back', shortLabel: 'Back', group: 'System', isAnalog: false },
  { id: 11, label: 'Home', shortLabel: 'Home', group: 'System', isAnalog: false },
  { id: 12, label: 'L-Stick Click', shortLabel: 'L3', group: 'LeftStick', isAnalog: false },
  { id: 13, label: 'R-Stick Click', shortLabel: 'R3', group: 'RightStick', isAnalog: false },
  { id: 14, label: 'LB', shortLabel: 'LB', group: 'Shoulder', isAnalog: false },
  { id: 15, label: 'RB', shortLabel: 'RB', group: 'Shoulder', isAnalog: false },
  { id: 16, label: 'L-Stick Up', shortLabel: 'LS↑', group: 'LeftStick', isAnalog: true },
  { id: 17, label: 'L-Stick Down', shortLabel: 'LS↓', group: 'LeftStick', isAnalog: true },
  { id: 18, label: 'L-Stick Left', shortLabel: 'LS←', group: 'LeftStick', isAnalog: true },
  { id: 19, label: 'L-Stick Right', shortLabel: 'LS→', group: 'LeftStick', isAnalog: true },
  { id: 20, label: 'R-Stick Up', shortLabel: 'RS↑', group: 'RightStick', isAnalog: true },
  { id: 21, label: 'R-Stick Down', shortLabel: 'RS↓', group: 'RightStick', isAnalog: true },
  { id: 22, label: 'R-Stick Left', shortLabel: 'RS←', group: 'RightStick', isAnalog: true },
  { id: 23, label: 'R-Stick Right', shortLabel: 'RS→', group: 'RightStick', isAnalog: true },
  { id: 24, label: 'LT (Analog)', shortLabel: 'LT', group: 'Trigger', isAnalog: true },
  { id: 25, label: 'RT (Analog)', shortLabel: 'RT', group: 'Trigger', isAnalog: true },
] as const;

export function formatGamepadButton(id: number, short = false): string {
  const found = GAMEPAD_BUTTON_OPTIONS[id];
  if (!found) return short ? '' : 'None';
  return short ? found.shortLabel : found.label;
}
