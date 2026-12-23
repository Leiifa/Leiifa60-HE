/**
 * Custom `libhmk` (`373B:1123`) binary write encoders, safety validators
 * (`SP_BOOT 0xD4` guard), RGB preset mirror, and contiguous ranged-diff slicer.
 *
 * Every byte offset, little-endian integer packing, chunk limit, and safety
 * invariant matches `d:\Madlions\src\libhmk.rs` 100%.
 */

import {
  LIBHMK_CMD,
  LIBHMK_LIMITS,
  PERF_CONFIG_WIRE_LEN,
  PERF_FLAGS,
  PERF_MAX_PRIORITY_KEYS,
} from './constants';
import type {
  LibhmkActuation,
  LibhmkAdvancedKey,
  LibhmkGamepadOptions,
  LibhmkMacroNode,
  LibhmkOptions,
  LibhmkPerfConfig,
  LibhmkRgbGlobalState,
  LibhmkRgbIndicators,
  LibhmkRgbLayer,
  RgbColor,
} from './libhmk';

/** Special bootloader keycode (`SP_BOOT`) — blocked from new user bindings. */
export const LIBHMK_KC_SP_BOOT = 0xd4;

/** Keycode constants matching `KEYCODE_GROUPS` in `src/libhmk.rs`. */
export const LIBHMK_KEYCODE_NAMES: Readonly<Record<number, string>> = {
  0x00: 'None',
  0x01: 'Trans',
  0x02: 'A', 0x03: 'B', 0x04: 'C', 0x05: 'D', 0x06: 'E', 0x07: 'F',
  0x08: 'G', 0x09: 'H', 0x0a: 'I', 0x0b: 'J', 0x0c: 'K', 0x0d: 'L',
  0x0e: 'M', 0x0f: 'N', 0x10: 'O', 0x11: 'P', 0x12: 'Q', 0x13: 'R',
  0x14: 'S', 0x15: 'T', 0x16: 'U', 0x17: 'V', 0x18: 'W', 0x19: 'X',
  0x1a: 'Y', 0x1b: 'Z', 0x1c: '1', 0x1d: '2', 0x1e: '3', 0x1f: '4',
  0x20: '5', 0x21: '6', 0x22: '7', 0x23: '8', 0x24: '9', 0x25: '0',
  0x26: 'Enter', 0x27: 'Esc', 0x28: 'Bksp', 0x29: 'Tab', 0x2a: 'Space',
  0x2b: '-', 0x2c: '=', 0x2d: '[', 0x2e: ']', 0x2f: '\\',
  0x31: ';', 0x32: "'", 0x33: '`', 0x34: ',', 0x35: '.', 0x36: '/', 0x37: 'Caps',
  0x38: 'F1', 0x39: 'F2', 0x3a: 'F3', 0x3b: 'F4', 0x3c: 'F5', 0x3d: 'F6',
  0x3e: 'F7', 0x3f: 'F8', 0x40: 'F9', 0x41: 'F10', 0x42: 'F11', 0x43: 'F12',
  0x44: 'PrtSc', 0x47: 'Ins', 0x48: 'Home', 0x49: 'PgUp', 0x4a: 'Del', 0x4b: 'End', 0x4c: 'PgDn',
  0x4d: 'Right', 0x4e: 'Left', 0x4f: 'Down', 0x50: 'Up', 0x63: 'Menu',
  0x7b: 'L-Ctrl', 0x7c: 'L-Shift', 0x7d: 'L-Alt', 0x7e: 'L-Win',
  0x7f: 'R-Ctrl', 0x80: 'R-Shift', 0x81: 'R-Alt', 0x82: 'R-Win',
  0x86: 'Mute', 0x87: 'Vol+', 0x88: 'Vol-', 0x89: 'Next', 0x8a: 'Prev', 0x8b: 'Stop', 0x8c: 'Play/Pause',
  0x97: 'Bright+', 0x98: 'Bright-',
  0x9b: 'Mouse 1', 0x9c: 'Mouse 2', 0x9d: 'Mouse 3', 0x9e: 'Mouse 4', 0x9f: 'Mouse 5',
  0xc0: 'Fn L0', 0xc1: 'Fn L1', 0xc2: 'Fn L2', 0xc3: 'Fn L3',
  0xc8: 'Prof 1', 0xc9: 'Prof 2', 0xca: 'Prof 3', 0xcb: 'Prof 4',
  0xd0: 'Key Lock', 0xd1: 'Layer Lock', 0xd2: 'Prof Swap', 0xd3: 'Prof Next',
  0xd4: 'Boot (Blocked)',
};

export function libhmkKeycodeName(code: number): string {
  return LIBHMK_KEYCODE_NAMES[code] ?? `0x${(code & 0xff).toString(16).toUpperCase().padStart(2, '0')}`;
}

// ---------------------------------------------------------------------------
// Wire Encoders (100% parity with `to_wire` / `to_raw` in `src/libhmk.rs`)
// ---------------------------------------------------------------------------

export function encodeOptions(opts: LibhmkOptions): number {
  let raw = opts.rawExtra & ~((1 << 0) | (1 << 2)) & 0xffff;
  if (opts.xinputEnabled) raw |= 1 << 0;
  if (opts.highPollingRateEnabled) raw |= 1 << 2;
  return raw & 0xffff;
}

export function encodeOptionsBytes(opts: LibhmkOptions): Uint8Array {
  const raw = encodeOptions(opts);
  return new Uint8Array([raw & 0xff, (raw >>> 8) & 0xff]);
}

export function encodeActuation(act: LibhmkActuation): Uint8Array {
  return new Uint8Array([
    act.actuationPoint & 0xff,
    act.rtDown & 0xff,
    act.rtUp & 0xff,
    act.continuous ? 1 : 0,
  ]);
}

export function advancedKeyKindId(ak: LibhmkAdvancedKey): number {
  switch (ak.data.kind) {
    case 'none':
      return 0;
    case 'null_bind':
      return 1;
    case 'dks':
      return 2;
    case 'tap_hold':
      return 3;
    case 'toggle':
      return 4;
    case 'macro':
      return 5;
  }
}

export function encodeAdvancedKey(ak: LibhmkAdvancedKey): Uint8Array {
  const out = new Uint8Array(LIBHMK_LIMITS.ADV_KEY_WIRE_LEN);
  out[0] = ak.layer & 0xff;
  out[1] = ak.key & 0xff;
  out[2] = advancedKeyKindId(ak);
  switch (ak.data.kind) {
    case 'none':
      break;
    case 'null_bind':
      out[3] = ak.data.secondaryKey & 0xff;
      out[4] = ak.data.behavior & 0xff;
      out[5] = ak.data.bottomOutPoint & 0xff;
      break;
    case 'dks':
      out[3] = ak.data.keycodes[0] & 0xff;
      out[4] = ak.data.keycodes[1] & 0xff;
      out[5] = ak.data.keycodes[2] & 0xff;
      out[6] = ak.data.keycodes[3] & 0xff;
      out[7] = ak.data.bitmap[0] & 0xff;
      out[8] = ak.data.bitmap[1] & 0xff;
      out[9] = ak.data.bitmap[2] & 0xff;
      out[10] = ak.data.bitmap[3] & 0xff;
      out[11] = ak.data.bottomOutPoint & 0xff;
      break;
    case 'tap_hold': {
      const term = Math.max(0, Math.min(0xffff, Math.round(ak.data.tappingTerm)));
      out[3] = ak.data.tapKeycode & 0xff;
      out[4] = ak.data.holdKeycode & 0xff;
      out[5] = term & 0xff;
      out[6] = (term >>> 8) & 0xff;
      out[7] = ak.data.holdOnOtherKeyPress ? 1 : 0;
      break;
    }
    case 'toggle': {
      const term = Math.max(0, Math.min(0xffff, Math.round(ak.data.tappingTerm)));
      out[3] = ak.data.keycode & 0xff;
      out[4] = term & 0xff;
      out[5] = (term >>> 8) & 0xff;
      break;
    }
    case 'macro':
      out[3] = ak.data.head & 0xff;
      break;
  }
  return out;
}

export function encodeMacroNode(node: LibhmkMacroNode): Uint8Array {
  const action = node.action & 0x07;
  const delay = Math.max(0, Math.min(0x1fff, Math.round(node.delay)));
  const packed = (action | (delay << 3)) & 0xffff;
  return new Uint8Array([
    node.keycode & 0xff,
    packed & 0xff,
    (packed >>> 8) & 0xff,
    node.next & 0xff,
  ]);
}

export function encodeGamepadOptions(opts: LibhmkGamepadOptions): Uint8Array {
  const out = new Uint8Array(9);
  for (let i = 0; i < 4; i++) {
    out[i * 2] = opts.analogCurve[i][0] & 0xff;
    out[i * 2 + 1] = opts.analogCurve[i][1] & 0xff;
  }
  let flags = 0;
  if (opts.keyboardEnabled) flags |= 1 << 0;
  if (opts.gamepadOverride) flags |= 1 << 1;
  if (opts.squareJoystick) flags |= 1 << 2;
  if (opts.snappyJoystick) flags |= 1 << 3;
  out[8] = flags;
  return out;
}

export function encodeRgbGlobalState(st: LibhmkRgbGlobalState): Uint8Array {
  return new Uint8Array([
    st.brightness & 0xff,
    st.brightnessUnlock ? 1 : 0,
    st.tachyonMode ? 1 : 0,
    st.presetId & 0xff,
    st.baseMode & 0xff,
    st.baseDir & 0xff,
    st.baseColorA.r & 0xff,
    st.baseColorA.g & 0xff,
    st.baseColorA.b & 0xff,
    st.baseColorB.r & 0xff,
    st.baseColorB.g & 0xff,
    st.baseColorB.b & 0xff,
  ]);
}

export function encodeRgbLayer(layer: LibhmkRgbLayer): Uint8Array {
  return new Uint8Array([
    layer.fxType & 0xff,
    layer.blend & 0xff,
    layer.dir & 0xff,
    layer.speed & 0xff,
    layer.width & 0xff,
    layer.opacity & 0xff,
    layer.colorA.r & 0xff,
    layer.colorA.g & 0xff,
    layer.colorA.b & 0xff,
    layer.colorB.r & 0xff,
    layer.colorB.g & 0xff,
    layer.colorB.b & 0xff,
  ]);
}

export function computeRgbIndicatorsFlags(ind: LibhmkRgbIndicators): number {
  let flags = ind.flags & ~0x3f;
  if (ind.capsEnabled) flags |= 1 << 0;
  if (ind.fnEnabled) flags |= 1 << 1;
  if (ind.smartGroups) flags |= 1 << 2;
  if (ind.dimUnmapped) flags |= 1 << 3;
  if (ind.showInTachyon) flags |= 1 << 4;
  if (ind.activeProfileHighlight) flags |= 1 << 5;
  return flags & 0xff;
}

export function encodeRgbIndicators(ind: LibhmkRgbIndicators): Uint8Array {
  const out = new Uint8Array(LIBHMK_LIMITS.RGB_INDICATORS_WIRE_LEN);
  out[0] = computeRgbIndicatorsFlags(ind);
  out[1] = 0; // reserved/padding byte (matching src/libhmk.rs line 291)
  const colors: RgbColor[] = [
    ind.capsColor,
    ind.fnLayerColors[0],
    ind.fnLayerColors[1],
    ind.fnLayerColors[2],
    ind.groupNavColor,
    ind.groupFkeyColor,
    ind.groupMediaColor,
    ind.groupSysColor,
  ];
  for (let i = 0; i < colors.length; i++) {
    const off = 2 + i * 3;
    out[off] = colors[i].r & 0xff;
    out[off + 1] = colors[i].g & 0xff;
    out[off + 2] = colors[i].b & 0xff;
  }
  return out;
}

/**
 * Sanitize a physical switch type ID for Custom Firmware v2.10+ (`3..9`, else `4`).
 * Rejects broken Stock HE 1.01 IDs `10`/`11` and out-of-range values identically to MCU.
 */
export function sanitizeSwitchType(id: number): number {
  const n = Number.isFinite(id) ? Math.trunc(id) : LIBHMK_LIMITS.SWITCH_TYPE_DEFAULT;
  return n >= LIBHMK_LIMITS.SWITCH_TYPE_MIN && n <= LIBHMK_LIMITS.SWITCH_TYPE_MAX
    ? n
    : LIBHMK_LIMITS.SWITCH_TYPE_DEFAULT;
}

/**
 * Encodes a `0xED` (`CMD_SET_SWITCH_TYPES`) Raw HID payload (62 bytes: `[0xED, types[0..60]]`).
 * Matches `encode_switch_types_request` in `src/libhmk.rs`.
 */
export function encodeSwitchTypesRequest(types: readonly number[]): Uint8Array {
  if (types.length !== LIBHMK_LIMITS.NUM_KEYS) {
    throw new Error(
      `switch_types length ${types.length} invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`,
    );
  }
  const req = new Uint8Array(1 + LIBHMK_LIMITS.NUM_KEYS);
  req[0] = LIBHMK_CMD.SET_SWITCH_TYPES;
  for (let i = 0; i < LIBHMK_LIMITS.NUM_KEYS; i++) {
    req[1 + i] = sanitizeSwitchType(types[i]);
  }
  return req;
}

/**
 * Sanitizes Hyper-Tachyon priority key indices: unique integers in `0..60`,
 * sorted ascending, capped at `PERF_MAX_PRIORITY_KEYS` (8).
 */
export function sanitizePriorityKeys(keys: readonly number[]): number[] {
  const seen = new Set<number>();
  for (const k of keys) {
    if (Number.isInteger(k) && k >= 0 && k < LIBHMK_LIMITS.NUM_KEYS) {
      seen.add(k);
    }
  }
  return Array.from(seen)
    .sort((a, b) => a - b)
    .slice(0, PERF_MAX_PRIORITY_KEYS);
}

/** Converts priority key indices (`0..60`) to a lossless `u64` `bigint` bitmask. */
export function keysToPriorityMaskBigInt(keys: readonly number[]): bigint {
  let mask = 0n;
  for (const k of sanitizePriorityKeys(keys)) {
    mask |= 1n << BigInt(k);
  }
  return mask;
}

/** Converts a `u64` `bigint` priority key bitmask into sorted key indices (`0..60`, max 8). */
export function priorityMaskBigIntToKeys(mask: bigint): number[] {
  const out: number[] = [];
  for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS && out.length < PERF_MAX_PRIORITY_KEYS; k++) {
    if ((mask & (1n << BigInt(k))) !== 0n) {
      out.push(k);
    }
  }
  return out;
}

/**
 * Encodes the 16-byte `perf_config_t` wire payload (bytes 1..16 after opcode):
 *   byte 0: `flags` (`u8`, mask `0x03`)
 *   bytes 1..7: `reserved` (7 zero bytes)
 *   bytes 8..15: `priority_key_mask` (`u64` little-endian bitmask)
 */
export function encodePerfConfigPayload(cfg: LibhmkPerfConfig): Uint8Array {
  const out = new Uint8Array(PERF_CONFIG_WIRE_LEN);
  let flags = 0;
  if (cfg.antiTouch) flags |= PERF_FLAGS.ANTI_TOUCH;
  if (cfg.hyperTachyon) flags |= PERF_FLAGS.HYPER_TACHYON;
  out[0] = flags & PERF_FLAGS.MASK;
  const mask = keysToPriorityMaskBigInt(cfg.priorityKeys);
  for (let i = 0; i < 8; i++) {
    out[8 + i] = Number((mask >> BigInt(i * 8)) & 0xffn);
  }
  return out;
}

/** Encodes a full `0xF0` (`CMD_SET_PERF_CONFIG`) request packet (17 bytes). */
export function encodeSetPerfConfigRequest(cfg: LibhmkPerfConfig): Uint8Array {
  const req = new Uint8Array(1 + PERF_CONFIG_WIRE_LEN);
  req[0] = LIBHMK_CMD.SET_PERF_CONFIG;
  req.set(encodePerfConfigPayload(cfg), 1);
  return req;
}

// ---------------------------------------------------------------------------
// Safety Validators (exact parity with `src/libhmk.rs` lines 1834-1884)
// ---------------------------------------------------------------------------

/**
 * Refuses newly binding `SP_BOOT (0xD4)` onto any key while preserving any
 * pre-existing `0xD4` (e.g. default Fn Layer 1 `\` at index 27).
 */
export function validateKeymapSpBoot(
  prev: readonly number[] | null | undefined,
  keys: readonly number[],
): void {
  if (keys.length !== LIBHMK_LIMITS.NUM_KEYS) {
    throw new Error(`Keymap length ${keys.length} invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
  }
  for (let i = 0; i < keys.length; i++) {
    if (keys[i] === LIBHMK_KC_SP_BOOT && (!prev || prev[i] !== LIBHMK_KC_SP_BOOT)) {
      throw new Error(`Refused to bind SP_BOOT (0xD4) to key ${i}`);
    }
  }
}

export function validateAdvancedKeySpBoot(ak: LibhmkAdvancedKey): void {
  switch (ak.data.kind) {
    case 'dks':
      if (ak.data.keycodes.includes(LIBHMK_KC_SP_BOOT)) {
        throw new Error('Refused to bind SP_BOOT (0xD4) in DKS advanced key');
      }
      break;
    case 'tap_hold':
      if (
        ak.data.tapKeycode === LIBHMK_KC_SP_BOOT ||
        ak.data.holdKeycode === LIBHMK_KC_SP_BOOT
      ) {
        throw new Error('Refused to bind SP_BOOT (0xD4) in Tap-Hold advanced key');
      }
      break;
    case 'toggle':
      if (ak.data.keycode === LIBHMK_KC_SP_BOOT) {
        throw new Error('Refused to bind SP_BOOT (0xD4) in Toggle advanced key');
      }
      break;
    case 'none':
    case 'null_bind':
    case 'macro':
      break;
  }
}

export function validateMacroNodeSpBoot(node: LibhmkMacroNode): void {
  if (node.keycode === LIBHMK_KC_SP_BOOT) {
    throw new Error('Refused to bind SP_BOOT (0xD4) in macro node');
  }
}

/**
 * Builds the `0xE8` (`CMD_RESET_KEY_CALIBRATION`) packet for 1..61 keys.
 * Matches `build_reset_key_cal_packet` in `src/libhmk.rs`.
 */
export function buildResetKeyCalPacket(keys: readonly number[]): Uint8Array {
  if (keys.length === 0 || keys.length > LIBHMK_LIMITS.NUM_KEYS) {
    throw new Error(
      `reset_key_calibration count ${keys.length} out of range (1..=${LIBHMK_LIMITS.NUM_KEYS})`,
    );
  }
  for (const k of keys) {
    if (!Number.isInteger(k) || k < 0 || k >= LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`reset_key_calibration key index ${k} out of range (0..${LIBHMK_LIMITS.NUM_KEYS})`);
    }
  }
  const req = new Uint8Array(2 + keys.length);
  req[0] = LIBHMK_CMD.RESET_KEY_CALIBRATION;
  req[1] = keys.length;
  for (let i = 0; i < keys.length; i++) {
    req[2 + i] = keys[i];
  }
  return req;
}

// ---------------------------------------------------------------------------
// Contiguous Changed Ranges Slicer (exact parity with `src/libhmk.rs:1815`)
// ---------------------------------------------------------------------------

export interface IndexRange {
  readonly start: number;
  readonly length: number;
}

/**
 * Splits differences between `oldArr` and `newArr` into contiguous `{ start, length }`
 * runs, each at most `maxChunk` items long so unchanged items never trigger flash writes.
 */
export function changedRanges<T>(
  oldArr: readonly T[],
  newArr: readonly T[],
  maxChunk: number,
  equals: (a: T, b: T) => boolean,
): IndexRange[] {
  const n = Math.min(oldArr.length, newArr.length);
  const maxC = Math.max(1, maxChunk);
  const out: IndexRange[] = [];
  let i = 0;
  while (i < n) {
    if (equals(oldArr[i], newArr[i])) {
      i += 1;
      continue;
    }
    const start = i;
    while (i < n && !equals(oldArr[i], newArr[i]) && i - start < maxC) {
      i += 1;
    }
    out.push({ start, length: i - start });
  }
  return out;
}

// ---------------------------------------------------------------------------
// RGB Preset Mirror (exact parity with `rgb_preset_config` in `src/libhmk.rs:341`)
// ---------------------------------------------------------------------------

function rgbFromHex(hex: number): RgbColor {
  return {
    r: (hex >>> 16) & 0xff,
    g: (hex >>> 8) & 0xff,
    b: hex & 0xff,
  };
}

function emptyLayer(): LibhmkRgbLayer {
  return {
    fxType: 0,
    blend: 0,
    dir: 0,
    speed: 0,
    width: 0,
    opacity: 0,
    colorA: { r: 0, g: 0, b: 0 },
    colorB: { r: 0, g: 0, b: 0 },
  };
}

function makeFx(
  fxType: number,
  blend: number,
  dir: number,
  speed: number,
  width: number,
  opacity: number,
  hexA: number,
  hexB: number,
): LibhmkRgbLayer {
  return {
    fxType,
    blend,
    dir,
    speed,
    width,
    opacity,
    colorA: rgbFromHex(hexA),
    colorB: rgbFromHex(hexB),
  };
}

/**
 * Mirrors firmware `rgb_apply_preset()` (`rgb_engine.c` / `src/libhmk.rs`) so
 * presets can be staged into the draft, previewed live, undone/redone, and
 * written only on Apply.
 */
export function rgbPresetConfig(
  presetId: number,
  brightnessUnlock = false,
): { rgb: LibhmkRgbGlobalState; layers: LibhmkRgbLayer[] } | null {
  const st: LibhmkRgbGlobalState = {
    brightness: 166,
    brightnessUnlock,
    tachyonMode: false,
    presetId,
    baseMode: 1,
    baseDir: 0,
    baseColorA: { r: 0, g: 0, b: 0 },
    baseColorB: { r: 0, g: 0, b: 0 },
  };
  const layers: LibhmkRgbLayer[] = [emptyLayer(), emptyLayer(), emptyLayer(), emptyLayer()];
  const setSolid = (hex: number) => {
    st.baseColorA = rgbFromHex(hex);
    st.baseColorB = rgbFromHex(hex);
  };

  switch (presetId) {
    case 0:
      setSolid(0x905c00);
      layers[0] = makeFx(6, 0, 0, 128, 128, 255, 0xffc400, 0xffffff);
      break;
    case 1:
      setSolid(0x086070);
      layers[0] = makeFx(6, 0, 0, 128, 128, 255, 0x00ffcc, 0xffd000);
      break;
    case 2:
      st.baseMode = 0;
      layers[0] = makeFx(1, 3, 0, 96, 200, 220, 0, 0);
      layers[1] = makeFx(6, 1, 0, 128, 128, 255, 0x808080, 0xffffff);
      break;
    case 3:
      st.brightness = 178;
      st.baseMode = 0;
      layers[0] = makeFx(6, 3, 0, 128, 128, 255, 0x00c0ff, 0xff20b0);
      break;
    case 4:
      st.baseMode = 2;
      st.baseColorA = rgbFromHex(0xff1e8e);
      st.baseColorB = rgbFromHex(0x00d4ff);
      layers[0] = makeFx(5, 1, 4, 144, 36, 255, 0xffe040, 0x401060);
      break;
    case 5:
      setSolid(0x550808);
      layers[0] = makeFx(3, 0, 0, 48, 128, 180, 0xff3800, 0x700a0a);
      layers[1] = makeFx(4, 1, 0, 128, 128, 255, 0xffd040, 0x902000);
      break;
    case 6:
      st.brightness = 140;
      st.tachyonMode = true;
      setSolid(0xffb820);
      break;
    case 7:
      st.brightness = 0;
      st.tachyonMode = true;
      st.baseMode = 0;
      break;
    default:
      return null;
  }

  return { rgb: st, layers };
}

/**
 * Interface satisfied by both `LibhmkClient` (real WebHID hardware) and
 * `DemoController` (in-memory editable Demo Mode) so `applyDiff()` and
 * `backup.ts` work identically in live and demo sessions.
 */
export interface LibhmkWriteTarget {
  withExclusiveLock<T>(fn: () => Promise<T>): Promise<T>;
  setOptions(opts: LibhmkOptions): Promise<void>;
  setProfile(profile: number): Promise<void>;
  resetProfile(profile: number): Promise<void>;
  duplicateProfile(dst: number, src: number): Promise<void>;
  setKeymapRange(profile: number, layer: number, offset: number, slice: readonly number[]): Promise<void>;
  setActuationRange(profile: number, offset: number, slice: readonly LibhmkActuation[]): Promise<void>;
  setAdvancedKeysRange(profile: number, startSlot: number, slots: readonly LibhmkAdvancedKey[]): Promise<void>;
  setMacrosRange(profile: number, startNode: number, nodes: readonly LibhmkMacroNode[]): Promise<void>;
  setGamepadButtonsRange(profile: number, offset: number, slice: readonly number[]): Promise<void>;
  setGamepadOptions(profile: number, opts: LibhmkGamepadOptions): Promise<void>;
  setRgbState(st: LibhmkRgbGlobalState): Promise<void>;
  setRgbLayer(idx: number, layer: LibhmkRgbLayer): Promise<void>;
  setRgbPerKeyRange(offset: number, colors: readonly RgbColor[]): Promise<void>;
  setRgbIndicators(ind: LibhmkRgbIndicators): Promise<void>;
  setSwitchTypes(types: readonly number[]): Promise<void>;
  setPerfConfig(cfg: LibhmkPerfConfig): Promise<void>;
  applyRgbPreset(presetId: number): Promise<void>;
  recalibrate(): Promise<void>;
  saveCalibrationThreshold(): Promise<void>;
  resetKeyCalibration(keys: readonly number[]): Promise<boolean>;
}
