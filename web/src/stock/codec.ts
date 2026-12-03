/**
 * Pure codecs, protocol helpers, and JSON validation for Stock HE 1.01 (`373B:1122`).
 *
 * Byte-for-byte parity with:
 * - `d:\Madlions\src\proto.rs`
 * - `d:\Madlions\src\backup.rs`
 * - `d:\Madlions\src\switches.rs`
 * - `d:\Madlions\src\features\lighting.rs`
 * - `d:\Madlions\src\features\keymap.rs`
 * - `d:\Madlions\src\features\advanced.rs`
 */

import {
  BLOCKED_STOCK_KEYCODES,
  BLOCKED_STOCK_SWITCH_TYPES,
  STOCK_COLS,
  STOCK_EMPTY_INDEX_SET,
  STOCK_KEYS,
  STOCK_LAYERS,
  STOCK_ROWS,
  type StockBackupJson,
  type StockBackupValidationResult,
  type StockLightingEffect,
  type StockLightInfo,
  type StockMacroAction,
  type StockPairMode,
  type StockRtEntry,
} from './types';

// ---------------------------------------------------------------------------
// Distance & integer helpers
// ---------------------------------------------------------------------------

/** Convert mm to big-endian 0.01 mm raw u16 (matches `proto::mm_to_raw`). */
export function mmToRaw(mm: number): number {
  return Math.max(0, Math.min(0xffff, Math.round(mm * 100)));
}

/** Convert 0.01 mm raw u16 to mm (matches `proto::raw_to_mm`). */
export function rawToMm(raw: number): number {
  return raw / 100;
}

export function readBe16(buf: Uint8Array, off: number): number {
  return ((buf[off] << 8) | buf[off + 1]) & 0xffff;
}

export function writeBe16(v: number): [number, number] {
  return [(v >> 8) & 0xff, v & 0xff];
}

export function parseRtBytes(buf: Uint8Array, off: number): StockRtEntry {
  return {
    on: buf[off] !== 0,
    release: rawToMm(readBe16(buf, off + 1)),
    press: rawToMm(readBe16(buf, off + 3)),
  };
}

export function encodeRtBytes(rt: StockRtEntry): [number, number, number, number, number] {
  const [rHi, rLo] = writeBe16(mmToRaw(rt.release));
  const [pHi, pLo] = writeBe16(mmToRaw(rt.press));
  return [rt.on ? 1 : 0, rHi, rLo, pHi, pLo];
}

// ---------------------------------------------------------------------------
// Lighting effect table & CIE 1931 read-back math (`src/features/lighting.rs`)
// ---------------------------------------------------------------------------

export const STOCK_LIGHTING_EFFECT_IDS: ReadonlyArray<readonly [Exclude<StockLightingEffect, { other: number }>, number]> = [
  ['off', 0x00],
  ['custom', 0x01],
  ['solid', 0x02],
  ['focus', 0x03],
  ['gradient_up_down', 0x04],
  ['gradient_left_right', 0x05],
  ['breathing', 0x06],
  ['band_white', 0x07],
  ['band_bright', 0x08],
  ['pinwheel_white', 0x09],
  ['spiral_white', 0x0b],
  ['rainbow_cycle', 0x0d],
  ['rainbow_pinwheel', 0x13],
  ['rainbow_pinwheels', 0x17],
  ['christmas', 0x19],
  ['hue_breathing', 0x1a],
  ['hue_wave', 0x1c],
  ['digital_rain', 0x1e],
  ['reactive', 0x1f],
  ['reactive_cross', 0x24],
  ['fingertip_rainbow', 0x27],
];

const EFFECT_BY_ID = new Map<number, Exclude<StockLightingEffect, { other: number }>>(
  STOCK_LIGHTING_EFFECT_IDS.map(([name, id]) => [id, name]),
);

const EFFECT_BY_NAME = new Map<string, number>(
  STOCK_LIGHTING_EFFECT_IDS.map(([name, id]) => [name, id]),
);

export function effectFromId(id: number): StockLightingEffect {
  return EFFECT_BY_ID.get(id) ?? { other: id };
}

export function effectToId(effect: StockLightingEffect): number {
  if (typeof effect === 'object' && effect !== null && 'other' in effect) {
    return effect.other & 0xff;
  }
  const id = EFFECT_BY_NAME.get(effect);
  if (id === undefined) {
    throw new Error(`Unknown Stock lighting effect: ${String(effect)}`);
  }
  return id;
}

export function isKnownWebLightingEffect(effect: StockLightingEffect): boolean {
  return typeof effect === 'string' && EFFECT_BY_NAME.has(effect);
}

export function formatHexRgb(r: number, g: number, b: number): string {
  const h = (n: number) => (n & 0xff).toString(16).padStart(2, '0');
  return `#${h(r)}${h(g)}${h(b)}`;
}

export function parseHexRgb(hex: string): [number, number, number] {
  const cleaned = hex.trim().replace(/^#/, '');
  if (!/^[0-9a-fA-F]{6}$/.test(cleaned)) {
    throw new Error(`Invalid RGB hex colour "${hex}"`);
  }
  const v = Number.parseInt(cleaned, 16);
  return [(v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff];
}

/** Exact 256-entry QMK CIE 1931 brightness table from Stock HE 1.01 (`0x08022650`). */
export const CIE1931_CURVE: readonly number[] = [
  0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2,
  2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4,
  4, 4, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 7, 7, 7, 7,
  7, 8, 8, 8, 8, 9, 9, 9, 9, 10, 10, 10, 11, 11, 11, 12,
  12, 12, 13, 13, 13, 14, 14, 14, 15, 15, 15, 16, 16, 17, 17, 17,
  18, 18, 19, 19, 20, 20, 21, 21, 22, 22, 23, 23, 24, 24, 25, 25,
  26, 26, 27, 27, 28, 29, 29, 30, 30, 31, 32, 32, 33, 34, 34, 35,
  36, 36, 37, 38, 38, 39, 40, 41, 41, 42, 43, 44, 45, 45, 46, 47,
  48, 49, 50, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62,
  63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 76, 77, 78, 79,
  80, 81, 83, 84, 85, 86, 88, 89, 90, 91, 93, 94, 95, 97, 98, 100,
  101, 102, 104, 105, 107, 108, 109, 111, 112, 114, 115, 117, 119, 120, 122, 123,
  125, 126, 128, 130, 131, 133, 135, 136, 138, 140, 142, 143, 145, 147, 149, 150,
  152, 154, 156, 158, 160, 162, 163, 165, 167, 169, 171, 173, 175, 177, 179, 181,
  183, 186, 188, 190, 192, 194, 196, 198, 201, 203, 205, 207, 209, 212, 214, 216,
  219, 221, 223, 226, 228, 231, 233, 235, 238, 240, 243, 245, 248, 250, 253, 255,
];

/** Exact integer `rgb_to_hsv` executed by Stock HE 1.01 (`0x08019F2A`). */
export function firmwareRgbToHsv(r: number, g: number, b: number): [number, number, number] {
  const mn = Math.min(r, g, b);
  const mx = Math.max(r, g, b);
  if (mx === 0) return [0, 0, 0];
  const delta = mx - mn;
  const s = Math.trunc((delta * 255) / mx) & 0xff;
  if (s === 0) return [0, 0, mx & 0xff];
  let h: number;
  if (r === mx) {
    h = Math.trunc((43 * (g - b)) / delta);
  } else if (g === mx) {
    h = Math.trunc((43 * (b - r)) / delta) + 85;
  } else {
    h = Math.trunc((43 * (r - g)) / delta) - 85;
  }
  return [h & 0xff, s, mx & 0xff];
}

/** Exact integer `hsv_to_rgb(hsv, use_cie1931=true)` executed by Stock HE 1.01 (`0x08019E48`). */
export function firmwareHsvToRgb(h: number, s: number, vIn: number): [number, number, number] {
  const v = CIE1931_CURVE[vIn & 0xff];
  if (s === 0) return [v, v, v];
  const region = Math.trunc((h * 6) / 255);
  const rem = (h * 6 - region * 255) & 0xff;
  const p = (((255 - s) * v) >> 8) & 0xff;
  const q = (((255 - ((s * rem) >> 8)) * v) >> 8) & 0xff;
  const t = (((255 - ((s * (255 - rem)) >> 8)) * v) >> 8) & 0xff;
  switch (region) {
    case 0:
    case 6:
      return [v, t, p];
    case 1:
      return [q, v, p];
    case 2:
      return [p, v, t];
    case 3:
      return [p, q, v];
    case 4:
      return [t, p, v];
    default:
      return [v, p, q];
  }
}

export function expectedLightInfoReadback(li: StockLightInfo, prev?: StockLightInfo): StockLightInfo {
  if (li.effect === 'off' && prev) {
    return { effect: 'off', speed: li.speed, color: prev.color, brightness: prev.brightness };
  }
  const [r, g, b] = parseHexRgb(li.color);
  const [h, s] = firmwareRgbToHsv(r, g, b);
  const v = Math.min(li.brightness, 200);
  const [rr, rg, rb] = firmwareHsvToRgb(h, s, v);
  return {
    effect: li.effect,
    speed: li.speed,
    color: formatHexRgb(rr, rg, rb),
    brightness: v,
  };
}

// ---------------------------------------------------------------------------
// Pair modes & advanced keycode classifier (`src/features/advanced.rs`)
// ---------------------------------------------------------------------------

const PAIR_MODES: readonly StockPairMode[] = [
  'none',
  'rappy_snappy',
  'socd_last_input',
  'socd_key1_wins',
  'socd_key2_wins',
  'socd_neutral',
  'oks',
];

export function pairModeFromId(id: number): StockPairMode {
  const mode = PAIR_MODES[id];
  if (!mode) throw new Error(`Unknown key-pair mode ${id}`);
  return mode;
}

export function pairModeToId(mode: StockPairMode): number {
  const idx = PAIR_MODES.indexOf(mode);
  if (idx === -1) throw new Error(`Unknown key-pair mode ${mode}`);
  return idx;
}

export type StockAdvancedRef =
  | { type: 'dks'; slot: number }
  | { type: 'mt'; slot: number }
  | { type: 'tgl'; slot: number };

export function classifyAdvancedKeycode(code: number): StockAdvancedRef | null {
  const cls = (code >> 8) & 0xff;
  const id = code & 0xff;
  if (cls === 0x57) {
    return id <= 0x13 ? { type: 'mt', slot: id } : { type: 'tgl', slot: id };
  }
  if (cls === 0x7e && id >= 0x05 && id < 0x05 + 20) {
    return { type: 'dks', slot: id - 0x05 };
  }
  return null;
}

// ---------------------------------------------------------------------------
// Macro encode / decode (`src/features/keymap.rs` lines 637-726)
// ---------------------------------------------------------------------------

const MACRO_PREFIX = 0x01;
const MACRO_TAP = 0x01;
const MACRO_DOWN = 0x02;
const MACRO_UP = 0x03;
const MACRO_DELAY = 0x04;
const MACRO_EXT_TAP = 0x05;
const MACRO_EXT_DOWN = 0x06;
const MACRO_EXT_UP = 0x07;

export function encodeMacroAction(action: StockMacroAction): number[] {
  if ('Tap' in action) return [MACRO_PREFIX, MACRO_TAP, action.Tap & 0xff];
  if ('Down' in action) return [MACRO_PREFIX, MACRO_DOWN, action.Down & 0xff];
  if ('Up' in action) return [MACRO_PREFIX, MACRO_UP, action.Up & 0xff];
  if ('Delay' in action) {
    const ms = action.Delay;
    const lo = Math.min((ms & 0xff) + 1, 0xff);
    const hi = Math.min(((ms >> 8) & 0xff) + 1, 0xff);
    return [MACRO_PREFIX, MACRO_DELAY, lo, hi];
  }
  if ('ExtTap' in action) {
    return [MACRO_PREFIX, MACRO_EXT_TAP, action.ExtTap & 0xff, (action.ExtTap >> 8) & 0xff];
  }
  if ('ExtDown' in action) {
    return [MACRO_PREFIX, MACRO_EXT_DOWN, action.ExtDown & 0xff, (action.ExtDown >> 8) & 0xff];
  }
  if ('ExtUp' in action) {
    return [MACRO_PREFIX, MACRO_EXT_UP, action.ExtUp & 0xff, (action.ExtUp >> 8) & 0xff];
  }
  if ('Char' in action) return [action.Char & 0xff];
  throw new Error('Unknown macro action');
}

export function encodeMacroBuffer(macros: StockMacroAction[][]): Uint8Array {
  const out: number[] = [];
  for (const m of macros) {
    for (const a of m) {
      out.push(...encodeMacroAction(a));
    }
    out.push(0);
  }
  return new Uint8Array(out);
}

export function decodeMacro(bytes: Uint8Array): StockMacroAction[] {
  const out: StockMacroAction[] = [];
  let i = 0;
  while (i < bytes.length) {
    if (bytes[i] !== MACRO_PREFIX) {
      out.push({ Char: bytes[i] });
      i += 1;
      continue;
    }
    if (i + 1 >= bytes.length) {
      throw new Error('Macro ends in the middle of an action');
    }
    const kind = bytes[i + 1];
    const len = kind === MACRO_TAP || kind === MACRO_DOWN || kind === MACRO_UP ? 3 : 4;
    if (kind < MACRO_TAP || kind > MACRO_EXT_UP) {
      throw new Error(`Unknown macro action type 0x${kind.toString(16)} at byte ${i}`);
    }
    if (i + len > bytes.length) {
      throw new Error('Macro ends in the middle of an action');
    }
    switch (kind) {
      case MACRO_TAP:
        out.push({ Tap: bytes[i + 2] });
        break;
      case MACRO_DOWN:
        out.push({ Down: bytes[i + 2] });
        break;
      case MACRO_UP:
        out.push({ Up: bytes[i + 2] });
        break;
      case MACRO_DELAY: {
        const lo = (bytes[i + 2] - 1) & 0xff;
        const hi = (bytes[i + 3] - 1) & 0xff;
        out.push({ Delay: lo | (hi << 8) });
        break;
      }
      case MACRO_EXT_TAP:
        out.push({ ExtTap: bytes[i + 2] | (bytes[i + 3] << 8) });
        break;
      case MACRO_EXT_DOWN:
        out.push({ ExtDown: bytes[i + 2] | (bytes[i + 3] << 8) });
        break;
      case MACRO_EXT_UP:
        out.push({ ExtUp: bytes[i + 2] | (bytes[i + 3] << 8) });
        break;
    }
    i += len;
  }
  return out;
}

export function decodeMacroBuffer(raw: Uint8Array, count: number): StockMacroAction[][] {
  const out: StockMacroAction[][] = [];
  let start = 0;
  for (let i = 0; i < raw.length && out.length < count; i++) {
    if (raw[i] === 0) {
      out.push(decodeMacro(raw.subarray(start, i)));
      start = i + 1;
    }
  }
  while (out.length < count) {
    out.push([]);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Backup JSON parser & validator (matching `backups/*.json` & `src/backup.rs`)
// ---------------------------------------------------------------------------

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function isFiniteNumber(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

/**
 * Parse and validate a `stock-default.json` string or object.
 * Guarantees 70-key matrix dimensions, valid RT/deadzone/keymap shapes,
 * and flags any blocked switch types (`10`/`11`) or dangerous keycodes (`0x7C00`/`0x7C03`).
 */
export function parseAndValidateStockBackup(input: string | unknown): StockBackupValidationResult {
  const errors: string[] = [];
  const warnings: string[] = [];

  let parsed: unknown = input;
  if (typeof input === 'string') {
    try {
      parsed = JSON.parse(input);
    } catch (err) {
      return {
        ok: false,
        errors: [`Invalid JSON: ${err instanceof Error ? err.message : String(err)}`],
        warnings: [],
        blockedSwitchTypeCount: 0,
        backup: null,
      };
    }
  }

  if (!isRecord(parsed)) {
    return {
      ok: false,
      errors: ['Backup root must be a JSON object'],
      warnings: [],
      blockedSwitchTypeCount: 0,
      backup: null,
    };
  }

  if (typeof parsed.device !== 'string' || parsed.device.trim().length === 0) {
    errors.push('Missing or invalid "device" string');
  }
  if (typeof parsed.he_version !== 'string' || parsed.he_version.trim().length === 0) {
    errors.push('Missing or invalid "he_version" string');
  } else if (parsed.he_version !== '1.01') {
    warnings.push(`Backup he_version is "${parsed.he_version}" (expected "1.01")`);
  }

  // switch_types (70 entries)
  let blockedSwitchTypeCount = 0;
  if (!Array.isArray(parsed.switch_types) || parsed.switch_types.length !== STOCK_KEYS) {
    errors.push(`"switch_types" must be an array of ${STOCK_KEYS} numbers`);
  } else {
    for (let i = 0; i < STOCK_KEYS; i++) {
      const t = parsed.switch_types[i];
      if (!isFiniteNumber(t) || !Number.isInteger(t) || t < 0 || t > 255) {
        errors.push(`Invalid switch_types[${i}]: ${String(t)}`);
        break;
      }
      if (!STOCK_EMPTY_INDEX_SET.has(i) && BLOCKED_STOCK_SWITCH_TYPES.has(t)) {
        blockedSwitchTypeCount++;
      }
    }
  }
  if (blockedSwitchTypeCount > 0) {
    warnings.push(
      `Backup contains ${blockedSwitchTypeCount} physical key(s) with blocked switch type 10 or 11 (HE 1.01 NULL vtable dead-key bug); those keys will be skipped safely on import.`,
    );
  }

  // actuation (70 entries)
  if (!Array.isArray(parsed.actuation) || parsed.actuation.length !== STOCK_KEYS) {
    errors.push(`"actuation" must be an array of ${STOCK_KEYS} numbers`);
  } else {
    for (let i = 0; i < STOCK_KEYS; i++) {
      const a = parsed.actuation[i];
      if (!isFiniteNumber(a) || a < 0 || a > 5.0) {
        errors.push(`Invalid actuation[${i}]: ${String(a)}`);
        break;
      }
    }
  }

  // rt (70 entries)
  if (!Array.isArray(parsed.rt) || parsed.rt.length !== STOCK_KEYS) {
    errors.push(`"rt" must be an array of ${STOCK_KEYS} Rapid Trigger objects`);
  } else {
    for (let i = 0; i < STOCK_KEYS; i++) {
      const r = parsed.rt[i];
      if (
        !isRecord(r) ||
        typeof r.on !== 'boolean' ||
        !isFiniteNumber(r.press) ||
        !isFiniteNumber(r.release)
      ) {
        errors.push(`Invalid rt[${i}] entry (expected { on, press, release })`);
        break;
      }
    }
  }

  // deadzone
  if (
    !isRecord(parsed.deadzone) ||
    !isFiniteNumber(parsed.deadzone.top) ||
    !isFiniteNumber(parsed.deadzone.bottom) ||
    parsed.deadzone.top < 0 ||
    parsed.deadzone.top > 1.0 ||
    parsed.deadzone.bottom < 0 ||
    parsed.deadzone.bottom > 1.0
  ) {
    errors.push('"deadzone" must have finite top/bottom numbers in [0.00..1.00]');
  }

  // keymap (<= 4 layers, each 70 entries)
  if (!Array.isArray(parsed.keymap) || parsed.keymap.length === 0 || parsed.keymap.length > STOCK_LAYERS) {
    errors.push(`"keymap" must be an array of 1..${STOCK_LAYERS} layers`);
  } else {
    let blockedKcCount = 0;
    for (let l = 0; l < parsed.keymap.length; l++) {
      const layer = parsed.keymap[l];
      if (!Array.isArray(layer) || layer.length !== STOCK_KEYS) {
        errors.push(`keymap layer ${l} must have ${STOCK_KEYS} entries`);
        break;
      }
      for (let i = 0; i < STOCK_KEYS; i++) {
        const code = layer[i];
        if (!isFiniteNumber(code) || !Number.isInteger(code) || code < 0 || code > 0xffff) {
          errors.push(`Invalid keycode at layer ${l} index ${i}: ${String(code)}`);
          break;
        }
        if (!STOCK_EMPTY_INDEX_SET.has(i) && BLOCKED_STOCK_KEYCODES.has(code)) {
          blockedKcCount++;
        }
      }
    }
    if (blockedKcCount > 0) {
      warnings.push(
        `Keymap contains ${blockedKcCount} blocked bootloader/wipe keycode(s) (0x7C00/0x7C03); they will be skipped on import.`,
      );
    }
  }

  // optional lighting sanity check if present
  if (parsed.lighting !== undefined && parsed.lighting !== null) {
    if (
      !isRecord(parsed.lighting) ||
      !isRecord(parsed.lighting.light_info) ||
      !isRecord(parsed.lighting.custom_colors) ||
      !Array.isArray(parsed.lighting.custom_colors.rows) ||
      parsed.lighting.custom_colors.rows.length !== STOCK_ROWS ||
      parsed.lighting.custom_colors.rows.some(
        (row: unknown) => !Array.isArray(row) || row.length !== STOCK_COLS,
      )
    ) {
      errors.push('"lighting" must contain valid light_info and 5×14 custom_colors.rows');
    }
  }

  return {
    ok: errors.length === 0,
    errors,
    warnings,
    blockedSwitchTypeCount,
    backup: errors.length === 0 ? (parsed as unknown as StockBackupJson) : null,
  };
}
