/**
 * Read-only Custom `libhmk` (`373B:1123`, `0xFFAB/0x00AB`, 64-byte reports)
 * protocol client and pure binary decoders matching `src/libhmk.rs` 100%.
 *
 * All multi-byte integers in `libhmk` are LITTLE-ENDIAN.
 * Milestone 1 is strictly read-only on configuration state, plus the explicit
 * `rebootToBootloader()` (`0x02`) and `reboot()` (`0x01`) helpers for the
 * Firmware Hub.
 */

import {
  ACT2_LIMITS,
  HEALTH_EXT_WIRE_LEN,
  HEALTH_FEAT_FLAGS,
  KEY_TO_MUX,
  LIBHMK_CMD,
  LIBHMK_LIMITS,
  PA7_KEYS,
  PERF_CONFIG_WIRE_LEN,
  PERF_FLAGS,
  PERF_MAX_PRIORITY_MUXES,
  RGB_IND_FLAGS,
} from './constants';
import { HidCommandQueue, type HidTransport } from './queue';
import {
  buildResetKeyCalPacket,
  encodeActuation,
  encodeAdvancedKey,
  encodeGamepadOptions,
  encodeMacroNode,
  encodeOptionsBytes,
  encodeRgbGlobalState,
  encodeRgbIndicators,
  encodeRgbLayer,
  encodeSetActuationHdRange,
  encodeSetPerfConfigRequest,
  encodeSwitchTypesRequest,
  fiveUmToMm,
  isActuationHdPackedValid,
  priorityMaskBigIntToKeys,
  sanitizeSwitchType,
  unpackActuationHd,
  validateAdvancedKeySpBoot,
  validateKeymapSpBoot,
  validateMacroNodeSpBoot,
  type LibhmkWriteTarget,
} from './libhmkWrite';

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface LibhmkMetadata {
  readonly numProfiles: number;
  readonly numLayers: number;
  readonly numKeys: number;
  readonly numAdvancedKeys: number;
  readonly numMacroNodes: number;
  readonly rgbLedCount: number;
  readonly rgbMaxLayers: number;
}

export interface LibhmkOptions {
  xinputEnabled: boolean;
  highPollingRateEnabled: boolean;
  /** Preserves reserved/unknown bits across read-modify-write. */
  rawExtra: number;
}

export interface LibhmkActuation {
  /** Travel units `0..255` (`255` = full travel). */
  actuationPoint: number;
  /** Rapid Trigger press sensitivity `0..255` (`0` = RT disabled). */
  rtDown: number;
  /** Rapid Trigger release sensitivity `0..255`. */
  rtUp: number;
  /** Continuous Rapid Trigger enabled. */
  continuous: boolean;
}

/**
 * High-resolution ACT2 per-key actuation entry (`0xF1` / `0xF2`, LeiifaMLv2 v2.15+).
 * Physical units of `0.005 mm` (5 um), supporting `0.01 mm` UI steps cleanly without rounding drift.
 */
export interface LibhmkActuationHd {
  /** Actuation point in 0.005 mm units (`2..800` -> `0.01..4.00 mm`). */
  act5um: number;
  /** Rapid Trigger press sensitivity in 0.005 mm units (`0` = RT disabled, `1..800`). */
  rtDown5um: number;
  /** Rapid Trigger release sensitivity in 0.005 mm units (`0` = mirror `rtDown5um`, `1..800`). */
  rtUp5um: number;
  /** Continuous Rapid Trigger enabled. */
  continuous: boolean;
}

export type LibhmkAdvancedKeyData =
  | { kind: 'none' }
  | { kind: 'null_bind'; secondaryKey: number; behavior: number; bottomOutPoint: number }
  | { kind: 'dks'; keycodes: [number, number, number, number]; bitmap: [number, number, number, number]; bottomOutPoint: number }
  | { kind: 'tap_hold'; tapKeycode: number; holdKeycode: number; tappingTerm: number; holdOnOtherKeyPress: boolean }
  | { kind: 'toggle'; keycode: number; tappingTerm: number }
  | { kind: 'macro'; head: number };

export interface LibhmkAdvancedKey {
  layer: number;
  key: number;
  data: LibhmkAdvancedKeyData;
}

export interface LibhmkMacroNode {
  keycode: number;
  /** 0=None, 1=Press, 2=Tap, 3=Release */
  action: number;
  /** 0..8191 ms */
  delay: number;
  /** 0..127 or 0xFF (`MACRO_NODE_NONE`) */
  next: number;
}

export interface LibhmkGamepadOptions {
  analogCurve: [[number, number], [number, number], [number, number], [number, number]];
  keyboardEnabled: boolean;
  gamepadOverride: boolean;
  squareJoystick: boolean;
  snappyJoystick: boolean;
}

export interface LibhmkRgbGlobalState {
  brightness: number;
  brightnessUnlock: boolean;
  tachyonMode: boolean;
  presetId: number;
  baseMode: number;
  baseDir: number;
  baseColorA: RgbColor;
  baseColorB: RgbColor;
}

export interface LibhmkRgbLayer {
  fxType: number;
  blend: number;
  dir: number;
  speed: number;
  width: number;
  opacity: number;
  colorA: RgbColor;
  colorB: RgbColor;
}

export interface LibhmkRgbIndicators {
  flags: number;
  capsEnabled: boolean;
  fnEnabled: boolean;
  smartGroups: boolean;
  dimUnmapped: boolean;
  showInTachyon: boolean;
  activeProfileHighlight: boolean;
  capsColor: RgbColor;
  fnLayerColors: [RgbColor, RgbColor, RgbColor];
  groupNavColor: RgbColor;
  groupFkeyColor: RgbColor;
  groupMediaColor: RgbColor;
  groupSysColor: RgbColor;
}

export interface LibhmkKeyCalInfo {
  liveSpan: number;
  savedSpan: number;
  isSaved: boolean;
  isUnsavedExpansion: boolean;
  needsCalibration: boolean;
}

export interface AnalogKeySample {
  /** Key index `0..60`. */
  keyIndex: number;
  /** Raw 12-bit/16-bit Hall ADC reading (`u16` LE). */
  adc: number;
  /** Normalized travel distance `0..255`. */
  distance: number;
  /** Travel depth in millimeters (`0.00..travelMm`). */
  mm: number;
  /** Exact physical travel in micrometers (`0..4000`) when sampled via `0xF3` (`ANALOG_INFO_HD`). */
  distanceUm?: number;
}

/**
 * Extended 24-byte `0xEE` Board Health diagnostics (`bytes 17..=40`, LeiifaMLv2 v2.15+).
 * Matches `analog_health_ext_t` in firmware and `BoardHealthExt` in `src/libhmk.rs` 100%.
 */
export interface BoardHealthExt {
  /** Measured scan-to-USB-IN latency in microseconds (`0` if SOF unlocked). */
  scanToUsbUs: number;
  /** USB 8K SOF phase jitter in `0.1 us` units (e.g. `6` = `0.6 us`). */
  sofJitterUsX10: number;
  /** Session minimum VDDA rail voltage in mV. */
  minVddaMv: number;
  /** Lifetime wear-leveling flash sector erase count. */
  wlEraseCount: number;
  /** PVM 2.9V brownout flash-write guard trip count since boot. */
  pvmBrownoutCount: number;
  /** Firmware capability & live runtime flags (`HEALTH_FEAT_FLAGS`). */
  fwFeatureFlags: number;
  /** Active Tachyon 2.0 distinct priority mux count (`0..4`). */
  activePrioMuxes: number;
  /** Live Q15 VDDA ratiometric gain (`32768` = `1.000x`). */
  vddaScaleQ15: number;
  /** Active NdFeB thermal span compensation in signed ppm (e.g. `-240` ppm). */
  thermalSpanPpm: number;
  /** Reserved for future v2.16+ diagnostics (`0`). */
  reservedExt: number;
}

export interface BoardHealth {
  vddaMv: number;
  pb0Adc: number;
  pa4Adc: number;
  tempDeciC: number;
  sysclkMhz: number;
  brownoutActive: boolean;
  /** Firmware minor revision encoded in `analog_health_t.reserved` (`0` = v2.11, `12` = v2.12, `15` = v2.15). */
  fwMinor?: number;
  frameSeq: number;
  /** Extended Loop 2 diagnostics present on LeiifaMLv2 v2.15+ (`fwMinor >= 15` and 41-byte reply). */
  ext?: BoardHealthExt | null;
}

export interface BoardHealthMeasurement {
  health: BoardHealth;
  scanHz: number | null;
}

/**
 * LeiifaMLv2 v2.14+ / v2.15+ Performance Config (`0xEF` / `0xF0`).
 * Wire layout (16 bytes after opcode):
 *   byte 1: flags (`ANTI_TOUCH = 1<<0`, `HYPER_TACHYON = 1<<1`, `TOURNAMENT_SAFE = 1<<2`)
 *   bytes 2..8: reserved (7 zero bytes)
 *   bytes 9..16: priorityKeyMask (`u64` LE bitmask for keys `0..60`, max 8 keys, <= 4 distinct muxes)
 */
export interface LibhmkPerfConfig {
  antiTouch: boolean;
  hyperTachyon: boolean;
  /** v2.15+ Tournament-Safe 1:1 mode (disables SOCD Null-Bind, Macros & multi-action DKS). */
  tournamentSafe?: boolean;
  /** Sorted unique key indices `0..60` (max 8 keys, <= 4 distinct muxes). */
  priorityKeys: number[];
}

export interface HyperTachyonPreset {
  readonly id: string;
  readonly label: string;
  readonly keys: readonly number[];
}

export const HYPER_TACHYON_PRESETS: readonly HyperTachyonPreset[] = [
  { id: 'wasd', label: 'WASD', keys: [16, 29, 30, 31] },
  { id: 'osu-l-quote', label: "osu! L + '", keys: [37, 39] },
  { id: 'osu-zx', label: 'osu! Z + X', keys: [42, 43] },
  { id: '4k-dfjk', label: '4K D F J K', keys: [31, 32, 35, 36] },
] as const;

const PA7_KEY_SET = new Set<number>(PA7_KEYS);
/** Loop 1/2 full 61-key BG sweep time in us (8*16us settle + 55*(26/28) + 6*(41/28) + 8*0.35 = 190.657 us -> 5,245 Hz). */
const LOOP1_BASE_SWEEP_US =
  8 * 16.0 + 55 * (26 / 28) + 6 * (41 / 28) + 8 * 0.35;
const LOOP1_NORMAL_KHZ = Math.round((1000 / LOOP1_BASE_SWEEP_US) * 100) / 100; // 5.25 kHz

/**
 * Exact Loop 1/2 mux-aware scan rate estimate for Tachyon 2.0 (168 MHz sysclk, 28 MHz ADC,
 * hybrid 13.5-cycle / 28.5-cycle PA7 sampling, 16 us TMR3 settle + ~0.35 us ISR + same-mux 12 ns swevt skip).
 */
export function estimateHyperTachyonRates(priorityKeysOrCount: readonly number[] | number): {
  priorityKhz: number;
  otherKhz: number;
} {
  if (typeof priorityKeysOrCount === 'number') {
    const n = Math.max(0, Math.min(PERF_MAX_PRIORITY_MUXES, Math.trunc(priorityKeysOrCount)));
    if (n === 0) return { priorityKhz: LOOP1_NORMAL_KHZ, otherKhz: LOOP1_NORMAL_KHZ };
    const tFull = LOOP1_BASE_SWEEP_US + 7 * n * (16.0 + 26 / 28 + 0.35);
    return {
      priorityKhz: Math.round((8000 / tFull) * 10) / 10,
      otherKhz: Math.round((1000 / tFull) * 100) / 100,
    };
  }
  const seen = new Set<number>();
  for (const k of priorityKeysOrCount) {
    if (Number.isInteger(k) && k >= 0 && k < KEY_TO_MUX.length) {
      seen.add(k);
      if (seen.size >= 8) break;
    }
  }
  if (seen.size === 0) return { priorityKhz: LOOP1_NORMAL_KHZ, otherKhz: LOOP1_NORMAL_KHZ };

  const muxNonPa7 = [0, 0, 0, 0, 0, 0, 0, 0];
  const muxPa7 = [0, 0, 0, 0, 0, 0, 0, 0];
  for (const k of seen) {
    const m = KEY_TO_MUX[k];
    if (PA7_KEY_SET.has(k)) {
      muxPa7[m] += 1;
    } else {
      muxNonPa7[m] += 1;
    }
  }

  const activeMuxes: number[] = [];
  let tPrioSum = 0;
  for (let m = 0; m < 8; m++) {
    if (muxNonPa7[m] > 0 || muxPa7[m] > 0) {
      activeMuxes.push(m);
      tPrioSum += 16.0 + muxNonPa7[m] * (26 / 28) + muxPa7[m] * (41 / 28) + 0.35;
    }
  }

  // Same-mux 12 ns TMR3->swevt skip: after each BG mux `bg`, the last active prio mux != bg
  // leaves the analog mux already settled if it equals `(bg + 1) % 8`.
  let sameMuxHits = 0;
  for (let bg = 0; bg < 8; bg++) {
    let lastMux = bg;
    for (const p of activeMuxes) {
      if (p !== bg) lastMux = p;
    }
    if (lastMux === (bg + 1) % 8) {
      sameMuxHits += 1;
    }
  }

  const tFull = LOOP1_BASE_SWEEP_US - sameMuxHits * 16.0 + 7 * tPrioSum;
  return {
    priorityKhz: Math.round((8000 / tFull) * 10) / 10,
    otherKhz: Math.round((1000 / tFull) * 100) / 100,
  };
}

export interface CustomReleaseInfo {
  /** Detected MAD60 HE V2 Custom firmware release string (e.g. `'v2.11'`, `'v2.10'`, `'v2.09'`, `'v2.04–v2.08'`, `'v2.00–v2.03'`). */
  readonly releaseVersion: string;
  /** Raw upstream `libhmk` HID protocol version from `CMD_FIRMWARE_VERSION (0x00)` (e.g. `'v1.08'`). */
  readonly protocolVersion: string;
  /** True when the board supports v2.09+ `0xEA` Caps/Fn RGB Indicators (backward-compatible flag). */
  readonly isLatestV209: boolean;
  /** True when the board supports the latest v2.11+ `0xEE` live Board Health telemetry. */
  readonly isLatest: boolean;
}

export interface LibhmkStatus {
  /** Raw `u16` `libhmk` HID protocol version returned by `CMD_FIRMWARE_VERSION (0x00)` (e.g. `0x0108`). */
  version: number;
  /** Detected MAD60 HE V2 Custom release string (e.g. `'v2.11'`). */
  versionString: string;
  /** Formatted upstream `libhmk` HID protocol version (e.g. `'v1.08'`). */
  protocolVersion: string;
  /** Active profile index `0..3`. */
  profile: number;
  metadata: LibhmkMetadata;
  options: LibhmkOptions;
  /** 4 layers x 61 keycodes. */
  keymaps: number[][];
  /** 61 per-key actuation configs (legacy `0..255`). */
  actuation: LibhmkActuation[];
  /** 61 per-key high-resolution ACT2 actuation configs (`0.005 mm` units) on LeiifaMLv2 v2.15+, or `null` on `<= v2.14`. */
  actuationHd?: LibhmkActuationHd[] | null;
  /** 32 advanced key slots. */
  advancedKeys: LibhmkAdvancedKey[];
  /** 128 macro nodes. */
  macros: LibhmkMacroNode[];
  /** 61 gamepad button mappings. */
  gamepadButtons: number[];
  gamepadOptions: LibhmkGamepadOptions;
  rgb: LibhmkRgbGlobalState | null;
  rgbLayers: LibhmkRgbLayer[];
  rgbPerKey: RgbColor[];
  indicators: LibhmkRgbIndicators | null;
  keyCal: LibhmkKeyCalInfo[] | null;
  /** Onboard 61-key physical switch type IDs (`3..9`) on Custom Firmware v2.10+ (`0xEC`), or `null` on `< v2.10`. */
  switchTypes: number[] | null;
  /** Live MCU & PCB analog health snapshot on Custom Firmware v2.11+ (`0xEE`), or `null` on `<= v2.10`. Read-only telemetry. */
  health?: BoardHealth | null;
  /** Live measured Hall-effect scan rate in Hz computed from `0xEE` `frameSeq` delta. Read-only telemetry. */
  measuredScanHz?: number | null;
  /** Anti-Touch & Hyper-Tachyon priority-key config on Custom Firmware v2.14+ (`0xEF`/`0xF0`), or `null` on `<= v2.13`. */
  perfConfig?: LibhmkPerfConfig | null;
}

export const RGB_BASE_MODES: readonly { id: number; name: string }[] = [
  { id: 0, name: 'Off' },
  { id: 1, name: 'Solid' },
  { id: 2, name: 'Gradient' },
  { id: 3, name: 'Per-Key Paint' },
];

export const RGB_FX_TYPES: readonly { id: number; name: string }[] = [
  { id: 0, name: 'Off' },
  { id: 1, name: 'Rainbow Wave' },
  { id: 2, name: 'Dual Color Wave' },
  { id: 3, name: 'Breathing' },
  { id: 4, name: 'Reactive Fade' },
  { id: 5, name: 'Shockwave Ripple' },
  { id: 6, name: 'Live RT Depth Glow' },
];

export const RGB_PRESET_NAMES: readonly string[] = [
  'Wootility Amber + RT Glow',
  'Deep Teal + RT Glow',
  'Spectrum Wave + RT Spark',
  'Touch Only (Stealth RT)',
  'Synthwave Sunset + Ripple',
  'Breathing Ember + Gold Trail',
  'Real Tachyon Esports',
  'Lights Out (Tachyon Stealth)',
];

// ---------------------------------------------------------------------------
// Distance / version helpers (exact parity with src/libhmk.rs & pages.rs)
// ---------------------------------------------------------------------------

/** Formats `u16` firmware version matching `pages.rs`: `0x0108` -> `'v1.08'`, `0x0209` -> `'v2.09'`. */
export function formatLibhmkVersion(version: number): string {
  const major = (version >>> 8) & 0xff;
  const minor = version & 0xff;
  return `v${major}.${String(minor).padStart(2, '0')}`;
}

/**
 * Detects the MAD60 HE V2 Custom firmware release from probed HID capabilities.
 *
 * On real hardware, `CMD_FIRMWARE_VERSION (0x00)` returns the upstream `libhmk`
 * HID protocol version (`0x0108` -> `'v1.08'`), NOT the MAD60 HE V2 release tag.
 * Feature probing distinguishes releases cleanly:
 * - `0xEE` (`health !== null`): `v2.11+` (Latest)
 * - `0xEC` (`switchTypes !== null`): `v2.10`
 * - `0xEA` (`indicators !== null`): `v2.09`
 * - `0xE9` (`keyCal !== null`): `v2.04–v2.08`
 * - `0xE0` (`rgb !== null`): `v2.00–v2.03`
 * - otherwise: raw `protocolVersion`
 */
export function detectCustomReleaseVersion(
  status: {
    version: number;
    rgb: unknown;
    keyCal: unknown;
    indicators: unknown;
    switchTypes?: unknown;
    health?: unknown;
    perfConfig?: unknown;
    actuationHd?: unknown;
  },
  flashedReleaseHint?: string | null,
): CustomReleaseInfo {
  const protocolVersion = formatLibhmkVersion(status.version);
  const hint = typeof flashedReleaseHint === 'string' && flashedReleaseHint.trim() ? flashedReleaseHint.trim() : null;
  const hasPerfConfig = status.perfConfig !== null && status.perfConfig !== undefined;
  const hasActuationHd =
    Array.isArray(status.actuationHd) && status.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS;

  if (status.health !== null && status.health !== undefined) {
    const rawFwMinor =
      typeof status.health === 'object' &&
      status.health !== null &&
      'fwMinor' in status.health &&
      typeof (status.health as { fwMinor?: unknown }).fwMinor === 'number'
        ? (status.health as { fwMinor: number }).fwMinor
        : 0;
    const detected =
      rawFwMinor >= 15
        ? `v2.${rawFwMinor}`
        : hasActuationHd
          ? 'v2.15'
          : rawFwMinor >= 12
            ? `v2.${rawFwMinor}`
            : hasPerfConfig
              ? 'v2.14'
              : 'v2.11';
    const releaseVersion = rawFwMinor >= 12 || hasActuationHd ? detected : (hint ?? detected);
    const isLatest =
      rawFwMinor >= 14 ||
      hasPerfConfig ||
      hasActuationHd ||
      (hint !== null && /^v?2\.(1[4-9]|[2-9]\d)/i.test(hint));
    return {
      releaseVersion,
      protocolVersion,
      isLatestV209: true,
      isLatest,
    };
  }
  if (hasActuationHd) {
    return {
      releaseVersion: 'v2.15',
      protocolVersion,
      isLatestV209: true,
      isLatest: true,
    };
  }
  if (hasPerfConfig) {
    return {
      releaseVersion: 'v2.14',
      protocolVersion,
      isLatestV209: true,
      isLatest: true,
    };
  }
  if (status.switchTypes !== null && status.switchTypes !== undefined) {
    return {
      releaseVersion: 'v2.10',
      protocolVersion,
      isLatestV209: true,
      isLatest: false,
    };
  }
  if (status.indicators !== null && status.indicators !== undefined) {
    return {
      releaseVersion: 'v2.09',
      protocolVersion,
      isLatestV209: true,
      isLatest: false,
    };
  }
  if (status.keyCal !== null && status.keyCal !== undefined) {
    return {
      releaseVersion: 'v2.04–v2.08',
      protocolVersion,
      isLatestV209: false,
      isLatest: false,
    };
  }
  if (status.rgb !== null && status.rgb !== undefined) {
    return {
      releaseVersion: 'v2.00–v2.03',
      protocolVersion,
      isLatestV209: false,
      isLatest: false,
    };
  }
  return {
    releaseVersion: protocolVersion,
    protocolVersion,
    isLatestV209: false,
    isLatest: false,
  };
}

/** Convert millimeters (`0..travelMm`) to libhmk `0..255` travel units. */
export function mmToDistFor(mm: number, travelMm: number): number {
  const maxF = Math.max(travelMm, 0.1);
  const maxT = Math.round(maxF * 1000) / 1000;
  const clamped = Math.min(Math.max(mm, 0), maxF);
  const m = Math.round(clamped * 10000) / 10000;
  return Math.min(255, Math.max(0, Math.round((m / maxT) * 255)));
}

/** Convert libhmk `0..255` travel units to millimeters (`0..travelMm`). */
export function distToMmFor(d: number, travelMm: number): number {
  return (d / 255) * Math.max(travelMm, 0.1);
}

/** Monotonic display readback matching `display_mm_for` in `src/libhmk.rs`. */
export function displayMmFor(d: number, travelMm: number): number {
  const maxT = Math.round(Math.max(travelMm, 0.1) * 1000) / 1000;
  const exact = (d / 255) * maxT;
  const snap05 = Math.round(exact * 20) / 20;
  if (mmToDistFor(snap05, travelMm) === d) {
    return snap05;
  }
  return Math.round(exact * 100) / 100;
}

/** Returns true if `status` carries v2.15+ ACT2 high-resolution actuation data (`0xF1`/`0xF2`). */
export function supportsActuationHd(
  status: Pick<LibhmkStatus, 'actuationHd'> | null | undefined,
): boolean {
  return Boolean(
    status &&
      Array.isArray(status.actuationHd) &&
      status.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS,
  );
}

/** Returns true if `status` runs v2.15+ firmware supporting `PERF_FLAG_TOURNAMENT_SAFE` (bit 2). */
export function supportsTournamentSafe(
  status: Pick<LibhmkStatus, 'perfConfig' | 'health' | 'actuationHd'> | null | undefined,
): boolean {
  if (!status || !status.perfConfig) return false;
  if ((status.health?.fwMinor ?? 0) >= 15) return true;
  if (supportsActuationHd(status)) return true;
  return ((status.health?.ext?.fwFeatureFlags ?? 0) & HEALTH_FEAT_FLAGS.TOURNAMENT_SAFE_AVAIL) !== 0;
}

/** Reads key actuation point in mm (exact `0.005 mm` ACT2 when present, else legacy `displayMmFor`). */
export function getKeyActuationMm(
  status: Pick<LibhmkStatus, 'actuation' | 'actuationHd'>,
  keyIdx: number,
  travelMm: number,
): number {
  const hd = status.actuationHd?.[keyIdx];
  if (hd) return fiveUmToMm(hd.act5um);
  const leg = status.actuation[keyIdx];
  return leg ? displayMmFor(leg.actuationPoint, travelMm) : 1.6;
}

/** Reads key Rapid Trigger press sensitivity in mm (`0` = RT disabled). */
export function getKeyRtDownMm(
  status: Pick<LibhmkStatus, 'actuation' | 'actuationHd'>,
  keyIdx: number,
  travelMm: number,
): number {
  const hd = status.actuationHd?.[keyIdx];
  if (hd) return fiveUmToMm(hd.rtDown5um);
  const leg = status.actuation[keyIdx];
  return leg ? displayMmFor(leg.rtDown, travelMm) : 0;
}

/** Reads key Rapid Trigger release sensitivity in mm (mirrors press when 0). */
export function getKeyRtUpMm(
  status: Pick<LibhmkStatus, 'actuation' | 'actuationHd'>,
  keyIdx: number,
  travelMm: number,
): number {
  const hd = status.actuationHd?.[keyIdx];
  if (hd) return fiveUmToMm(hd.rtUp5um > 0 ? hd.rtUp5um : hd.rtDown5um);
  const leg = status.actuation[keyIdx];
  if (!leg) return 0;
  return displayMmFor(leg.rtUp > 0 ? leg.rtUp : leg.rtDown, travelMm);
}

/** Returns true if Rapid Trigger is active on `keyIdx`. */
export function isKeyRtEnabled(
  status: Pick<LibhmkStatus, 'actuation' | 'actuationHd'>,
  keyIdx: number,
): boolean {
  const hd = status.actuationHd?.[keyIdx];
  if (hd) return hd.rtDown5um > 0;
  return (status.actuation[keyIdx]?.rtDown ?? 0) > 0;
}

/** Returns true if Continuous Rapid Trigger is enabled on `keyIdx`. */
export function isKeyRtContinuous(
  status: Pick<LibhmkStatus, 'actuation' | 'actuationHd'>,
  keyIdx: number,
): boolean {
  const hd = status.actuationHd?.[keyIdx];
  if (hd) return hd.continuous;
  return Boolean(status.actuation[keyIdx]?.continuous);
}

/** Returns true if RT release sensitivity differs from press sensitivity on `keyIdx`. */
export function isKeyRtSplit(
  status: Pick<LibhmkStatus, 'actuation' | 'actuationHd'>,
  keyIdx: number,
): boolean {
  const hd = status.actuationHd?.[keyIdx];
  if (hd) return hd.rtDown5um > 0 && hd.rtUp5um > 0 && hd.rtUp5um !== hd.rtDown5um;
  const leg = status.actuation[keyIdx];
  return Boolean(leg && leg.rtDown > 0 && leg.rtUp > 0 && leg.rtUp !== leg.rtDown);
}

// ---------------------------------------------------------------------------
// Pure binary decoders (exact byte offsets & little-endianness from libhmk.rs)
// ---------------------------------------------------------------------------

function readU16Le(buf: Uint8Array, offset: number): number {
  return (buf[offset] | (buf[offset + 1] << 8)) >>> 0;
}

function readI16Le(buf: Uint8Array, offset: number): number {
  const u = readU16Le(buf, offset);
  return u >= 0x8000 ? u - 0x10000 : u;
}

function readU32Le(buf: Uint8Array, offset: number): number {
  return (
    (buf[offset] |
      (buf[offset + 1] << 8) |
      (buf[offset + 2] << 16) |
      (buf[offset + 3] << 24)) >>>
    0
  );
}

export function decodeFirmwareVersion(reply: Uint8Array): number {
  if (reply.length < 3) {
    throw new Error(`Short CMD_FIRMWARE_VERSION reply (${reply.length} < 3)`);
  }
  return readU16Le(reply, 1);
}

export function decodeOptions(raw: number): LibhmkOptions {
  const masked = raw & 0xffff;
  return {
    xinputEnabled: (masked & (1 << 0)) !== 0,
    highPollingRateEnabled: (masked & (1 << 2)) !== 0,
    rawExtra: masked & ~((1 << 0) | (1 << 2)) & 0xffff,
  };
}

export function decodeOptionsReply(reply: Uint8Array): LibhmkOptions {
  if (reply.length < 3) {
    throw new Error(`Short CMD_GET_OPTIONS reply (${reply.length} < 3)`);
  }
  return decodeOptions(readU16Le(reply, 1));
}

export function decodeActuation(buf: Uint8Array, offset = 0): LibhmkActuation {
  if (buf.length < offset + 4) {
    throw new Error(`Short Actuation payload (${buf.length - offset} < 4)`);
  }
  return {
    actuationPoint: buf[offset],
    rtDown: buf[offset + 1],
    rtUp: buf[offset + 2],
    continuous: buf[offset + 3] !== 0,
  };
}

export function decodeAdvancedKey(buf: Uint8Array, offset = 0): LibhmkAdvancedKey {
  if (buf.length < offset + LIBHMK_LIMITS.ADV_KEY_WIRE_LEN) {
    throw new Error(`Short AdvancedKey payload (${buf.length - offset} < ${LIBHMK_LIMITS.ADV_KEY_WIRE_LEN})`);
  }
  const layer = buf[offset];
  const key = buf[offset + 1];
  const kind = buf[offset + 2];
  let data: LibhmkAdvancedKeyData;
  switch (kind) {
    case 1: // AK_TYPE_NULL_BIND
      data = {
        kind: 'null_bind',
        secondaryKey: buf[offset + 3],
        behavior: buf[offset + 4],
        bottomOutPoint: buf[offset + 5],
      };
      break;
    case 2: // AK_TYPE_DKS
      data = {
        kind: 'dks',
        keycodes: [buf[offset + 3], buf[offset + 4], buf[offset + 5], buf[offset + 6]],
        bitmap: [buf[offset + 7], buf[offset + 8], buf[offset + 9], buf[offset + 10]],
        bottomOutPoint: buf[offset + 11],
      };
      break;
    case 3: // AK_TYPE_TAP_HOLD
      data = {
        kind: 'tap_hold',
        tapKeycode: buf[offset + 3],
        holdKeycode: buf[offset + 4],
        tappingTerm: readU16Le(buf, offset + 5),
        holdOnOtherKeyPress: buf[offset + 7] !== 0,
      };
      break;
    case 4: // AK_TYPE_TOGGLE
      data = {
        kind: 'toggle',
        keycode: buf[offset + 3],
        tappingTerm: readU16Le(buf, offset + 4),
      };
      break;
    case 5: // AK_TYPE_MACRO
      data = {
        kind: 'macro',
        head: buf[offset + 3],
      };
      break;
    default:
      data = { kind: 'none' };
      break;
  }
  return { layer, key, data };
}

export function decodeMacroNode(buf: Uint8Array, offset = 0): LibhmkMacroNode {
  if (buf.length < offset + LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN) {
    throw new Error(`Short MacroNode payload (${buf.length - offset} < ${LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN})`);
  }
  const packed = readU16Le(buf, offset + 1);
  return {
    keycode: buf[offset],
    action: packed & 0x07,
    delay: (packed >>> 3) & 0x1fff,
    next: buf[offset + 3],
  };
}

export function decodeGamepadOptions(buf: Uint8Array, offset = 0): LibhmkGamepadOptions {
  if (buf.length < offset + 9) {
    throw new Error(`Short GamepadOptions payload (${buf.length - offset} < 9)`);
  }
  const flags = buf[offset + 8];
  return {
    analogCurve: [
      [buf[offset + 0], buf[offset + 1]],
      [buf[offset + 2], buf[offset + 3]],
      [buf[offset + 4], buf[offset + 5]],
      [buf[offset + 6], buf[offset + 7]],
    ],
    keyboardEnabled: (flags & (1 << 0)) !== 0,
    gamepadOverride: (flags & (1 << 1)) !== 0,
    squareJoystick: (flags & (1 << 2)) !== 0,
    snappyJoystick: (flags & (1 << 3)) !== 0,
  };
}

export function decodeRgbGlobalState(buf: Uint8Array, offset = 0): LibhmkRgbGlobalState {
  if (buf.length < offset + 12) {
    throw new Error(`Short RgbGlobalState payload (${buf.length - offset} < 12)`);
  }
  return {
    brightness: buf[offset + 0],
    brightnessUnlock: buf[offset + 1] !== 0,
    tachyonMode: buf[offset + 2] !== 0,
    presetId: buf[offset + 3],
    baseMode: buf[offset + 4],
    baseDir: buf[offset + 5],
    baseColorA: { r: buf[offset + 6], g: buf[offset + 7], b: buf[offset + 8] },
    baseColorB: { r: buf[offset + 9], g: buf[offset + 10], b: buf[offset + 11] },
  };
}

export function decodeRgbLayer(buf: Uint8Array, offset = 0): LibhmkRgbLayer {
  if (buf.length < offset + 12) {
    throw new Error(`Short RgbLayer payload (${buf.length - offset} < 12)`);
  }
  return {
    fxType: buf[offset + 0],
    blend: buf[offset + 1],
    dir: buf[offset + 2],
    speed: buf[offset + 3],
    width: buf[offset + 4],
    opacity: buf[offset + 5],
    colorA: { r: buf[offset + 6], g: buf[offset + 7], b: buf[offset + 8] },
    colorB: { r: buf[offset + 9], g: buf[offset + 10], b: buf[offset + 11] },
  };
}

/**
 * Decodes v2.09+ Caps Lock & Fn Layer RGB Indicators (`0xEA`).
 * Exact wire layout from `src/libhmk.rs` (26 bytes):
 *   byte 0: flags
 *   byte 1: reserved/padding
 *   bytes 2..4: caps_color
 *   bytes 5..13: fn_layer_colors[0..3]
 *   bytes 14..16: group_nav_color
 *   bytes 17..19: group_fkey_color
 *   bytes 20..22: group_media_color
 *   bytes 23..25: group_sys_color
 */
export function decodeRgbIndicators(buf: Uint8Array, offset = 0): LibhmkRgbIndicators {
  if (buf.length < offset + LIBHMK_LIMITS.RGB_INDICATORS_WIRE_LEN) {
    throw new Error(
      `Short RgbIndicators payload (${buf.length - offset} < ${LIBHMK_LIMITS.RGB_INDICATORS_WIRE_LEN})`,
    );
  }
  const flags = buf[offset];
  const colorAt = (rel: number): RgbColor => ({
    r: buf[offset + rel],
    g: buf[offset + rel + 1],
    b: buf[offset + rel + 2],
  });
  return {
    flags,
    capsEnabled: (flags & RGB_IND_FLAGS.CAPS_EN) !== 0,
    fnEnabled: (flags & RGB_IND_FLAGS.FN_EN) !== 0,
    smartGroups: (flags & RGB_IND_FLAGS.FN_SMART_GROUPS) !== 0,
    dimUnmapped: (flags & RGB_IND_FLAGS.FN_DIM_UNMAPPED) !== 0,
    showInTachyon: (flags & RGB_IND_FLAGS.SHOW_IN_TACHYON) !== 0,
    activeProfileHighlight: (flags & RGB_IND_FLAGS.ACTIVE_PROFILE) !== 0,
    capsColor: colorAt(2),
    fnLayerColors: [colorAt(5), colorAt(8), colorAt(11)],
    groupNavColor: colorAt(14),
    groupFkeyColor: colorAt(17),
    groupMediaColor: colorAt(20),
    groupSysColor: colorAt(23),
  };
}

export function decodeAnalogChunk(
  reply: Uint8Array,
  keyOffset: number,
  travelMm = 4.0,
): AnalogKeySample[] {
  const count = Math.min(21, LIBHMK_LIMITS.NUM_KEYS - keyOffset);
  if (reply.length < 1 + count * 3) {
    throw new Error(`Short CMD_ANALOG_INFO reply (${reply.length} < ${1 + count * 3})`);
  }
  const samples: AnalogKeySample[] = [];
  for (let i = 0; i < count; i++) {
    const b = 1 + i * 3;
    const adc = readU16Le(reply, b);
    const distance = reply[b + 2];
    samples.push({
      keyIndex: keyOffset + i,
      adc,
      distance,
      mm: distToMmFor(distance, travelMm),
    });
  }
  return samples;
}

export function decodeKeyCalChunk(reply: Uint8Array, count: number): LibhmkKeyCalInfo[] {
  if (reply.length < 1 + count * 4) {
    throw new Error(`Short CMD_GET_KEY_CALIBRATION reply (${reply.length} < ${1 + count * 4})`);
  }
  const items: LibhmkKeyCalInfo[] = [];
  for (let i = 0; i < count; i++) {
    const b = 1 + i * 4;
    const liveSpan = readU16Le(reply, b);
    const savedSpan = readU16Le(reply, b + 2);
    const isSaved = savedSpan > 0;
    const expansionMargin = Math.max(120, Math.round(savedSpan * 0.1));
    const isUnsavedExpansion = isSaved && liveSpan > savedSpan + expansionMargin;
    items.push({
      liveSpan,
      savedSpan,
      isSaved,
      isUnsavedExpansion,
      needsCalibration: !isSaved || isUnsavedExpansion,
    });
  }
  return items;
}

export function decodeSwitchTypesReply(reply: Uint8Array): number[] {
  if (reply.length < 1 + LIBHMK_LIMITS.NUM_KEYS) {
    throw new Error(
      `Short CMD_GET_SWITCH_TYPES reply (${reply.length} < ${1 + LIBHMK_LIMITS.NUM_KEYS})`,
    );
  }
  if (reply[0] !== LIBHMK_CMD.GET_SWITCH_TYPES) {
    throw new Error(
      `Unexpected CMD_GET_SWITCH_TYPES opcode 0x${reply[0].toString(16).padStart(2, '0').toUpperCase()}`,
    );
  }
  const out: number[] = new Array<number>(LIBHMK_LIMITS.NUM_KEYS);
  for (let i = 0; i < LIBHMK_LIMITS.NUM_KEYS; i++) {
    out[i] = sanitizeSwitchType(reply[1 + i]);
  }
  return out;
}

/**
 * Decodes a `0xF1` (`CMD_GET_ACTUATION_HD`) reply chunk (`[0xF1, count * u32 LE]`).
 * `anyValid` is true iff at least one entry has bit 31 (`valid`) set, allowing clean
 * fallback if a pre-v2.15 mock/bridge echoes all-zero bytes.
 */
export function decodeActuationHdChunk(
  reply: Uint8Array,
  count: number,
): { entries: LibhmkActuationHd[]; anyValid: boolean } {
  if (reply.length < 1 + count * 4) {
    throw new Error(`Short CMD_GET_ACTUATION_HD reply (${reply.length} < ${1 + count * 4})`);
  }
  if (reply[0] !== LIBHMK_CMD.GET_ACTUATION_HD) {
    throw new Error(
      `Unexpected CMD_GET_ACTUATION_HD opcode 0x${reply[0].toString(16).padStart(2, '0').toUpperCase()}`,
    );
  }
  const entries: LibhmkActuationHd[] = [];
  let anyValid = false;
  for (let i = 0; i < count; i++) {
    const raw = readU32Le(reply, 1 + i * 4);
    if (isActuationHdPackedValid(raw)) anyValid = true;
    entries.push(unpackActuationHd(raw));
  }
  return { entries, anyValid };
}

/**
 * Decodes a `0xF3` (`CMD_ANALOG_INFO_HD`) reply chunk (`[0xF3, count * { u16 LE adc, u16 LE distanceUm }]`).
 */
export function decodeAnalogHdChunk(
  reply: Uint8Array,
  keyOffset: number,
  travelMm = 4.0,
): AnalogKeySample[] {
  const count = Math.min(ACT2_LIMITS.ANALOG_HD_KEYS_PER_PACKET, LIBHMK_LIMITS.NUM_KEYS - keyOffset);
  if (reply.length < 1 + count * 4) {
    throw new Error(`Short CMD_ANALOG_INFO_HD reply (${reply.length} < ${1 + count * 4})`);
  }
  if (reply[0] !== LIBHMK_CMD.ANALOG_INFO_HD) {
    throw new Error(
      `Unexpected CMD_ANALOG_INFO_HD opcode 0x${reply[0].toString(16).padStart(2, '0').toUpperCase()}`,
    );
  }
  const samples: AnalogKeySample[] = [];
  for (let i = 0; i < count; i++) {
    const b = 1 + i * 4;
    const adc = readU16Le(reply, b);
    const distanceUm = Math.min(4000, readU16Le(reply, b + 2));
    const mm = distanceUm / 1000;
    samples.push({
      keyIndex: keyOffset + i,
      adc,
      distance: mmToDistFor(mm, travelMm),
      mm,
      distanceUm,
    });
  }
  return samples;
}

/**
 * Decodes a `0xEE` (`CMD_GET_HEALTH`) Raw HID reply (`[0xEE, analog_health_t (16 B LE)]` + optional
 * 24 B v2.15+ `analog_health_ext_t` in bytes `17..=40`) matching `decode_health_reply()` in `src/libhmk.rs` 100%.
 */
export function decodeHealthReply(rep: Uint8Array): BoardHealth {
  if (rep.length < 17) {
    throw new Error(`Short CMD_GET_HEALTH reply (${rep.length} < 17)`);
  }
  if (rep[0] !== LIBHMK_CMD.GET_HEALTH) {
    throw new Error(
      `Unexpected CMD_GET_HEALTH opcode 0x${rep[0].toString(16).padStart(2, '0').toUpperCase()}`,
    );
  }
  const tempDeciC = readI16Le(rep, 7);
  const fwMinor = rep[12];
  const frameSeq = readU32Le(rep, 13);
  const base: BoardHealth = {
    vddaMv: readU16Le(rep, 1),
    pb0Adc: readU16Le(rep, 3),
    pa4Adc: readU16Le(rep, 5),
    tempDeciC,
    sysclkMhz: readU16Le(rep, 9),
    brownoutActive: rep[11] !== 0,
    fwMinor,
    frameSeq,
  };
  if (fwMinor >= 15 && rep.length >= 17 + HEALTH_EXT_WIRE_LEN) {
    base.ext = {
      scanToUsbUs: readU16Le(rep, 17),
      sofJitterUsX10: readU16Le(rep, 19),
      minVddaMv: readU16Le(rep, 21),
      wlEraseCount: readU32Le(rep, 23),
      pvmBrownoutCount: readU16Le(rep, 27),
      fwFeatureFlags: readU32Le(rep, 29),
      activePrioMuxes: readU16Le(rep, 33),
      vddaScaleQ15: readU16Le(rep, 35),
      thermalSpanPpm: readI16Le(rep, 37),
      reservedExt: readU16Le(rep, 39),
    };
  }
  return base;
}

/**
 * Decodes a `0xEF` (`CMD_GET_PERF_CONFIG`) Raw HID reply (`[0xEF, perf_config_t (16 B LE)]`).
 * Matches `fw-core` and `desktop-app` byte-for-byte:
 *   byte 1: flags (`ANTI_TOUCH = 1<<0`, `HYPER_TACHYON = 1<<1`, `TOURNAMENT_SAFE = 1<<2`, mask `0x07`)
 *   bytes 2..8: reserved
 *   bytes 9..16: priorityKeyMask (`u64` LE bitmask for keys `0..60`, max 8 set)
 */
export function decodePerfConfigReply(rep: Uint8Array): LibhmkPerfConfig {
  if (rep.length < 1 + PERF_CONFIG_WIRE_LEN) {
    throw new Error(
      `Short CMD_GET_PERF_CONFIG reply (${rep.length} < ${1 + PERF_CONFIG_WIRE_LEN})`,
    );
  }
  if (rep[0] !== LIBHMK_CMD.GET_PERF_CONFIG) {
    throw new Error(
      `Unexpected CMD_GET_PERF_CONFIG opcode 0x${rep[0].toString(16).padStart(2, '0').toUpperCase()}`,
    );
  }
  const flags = rep[1] & PERF_FLAGS.MASK;
  let mask = 0n;
  for (let i = 0; i < 8; i++) {
    mask |= BigInt(rep[9 + i]) << BigInt(i * 8);
  }
  return {
    antiTouch: (flags & PERF_FLAGS.ANTI_TOUCH) !== 0,
    hyperTachyon: (flags & PERF_FLAGS.HYPER_TACHYON) !== 0,
    tournamentSafe: (flags & PERF_FLAGS.TOURNAMENT_SAFE) !== 0,
    priorityKeys: priorityMaskBigIntToKeys(mask),
  };
}

export function getLibhmkMetadata(): LibhmkMetadata {
  return {
    numProfiles: LIBHMK_LIMITS.NUM_PROFILES,
    numLayers: LIBHMK_LIMITS.NUM_LAYERS,
    numKeys: LIBHMK_LIMITS.NUM_KEYS,
    numAdvancedKeys: LIBHMK_LIMITS.NUM_ADVANCED_KEYS,
    numMacroNodes: LIBHMK_LIMITS.NUM_MACRO_NODES,
    rgbLedCount: LIBHMK_LIMITS.RGB_LED_COUNT,
    rgbMaxLayers: LIBHMK_LIMITS.RGB_MAX_LAYERS,
  };
}

// ---------------------------------------------------------------------------
// Read-only Custom libhmk WebHID client
// ---------------------------------------------------------------------------

export interface DepthPollingOptions {
  /** Target polling interval in ms. Defaults to `16` (~60 Hz). */
  intervalMs?: number;
  /** Physical switch travel in mm for depth conversion. Defaults to `4.0`. */
  travelMm?: number;
  /** Opt-in to probe `0xF3` (`ANALOG_INFO_HD`) even if `readStatus()` wasn't called first. */
  preferHdAnalog?: boolean;
  /** Optional error callback for transient/disconnect errors. */
  onError?: (err: Error) => void;
}

const KEY_CAL_CHUNKS: readonly (readonly [number, number])[] = [
  [0, 15],
  [15, 15],
  [30, 15],
  [45, 15],
  [60, 1],
];

const RGB_PER_KEY_CHUNKS: readonly (readonly [number, number])[] = [
  [0, 20],
  [20, 20],
  [40, 20],
  [60, 1],
];

const ANALOG_OFFSETS: readonly number[] = [0, 21, 42];

export class LibhmkClient implements LibhmkWriteTarget {
  readonly queue: HidCommandQueue;
  private pollTimer: ReturnType<typeof setTimeout> | null = null;
  private pollGeneration = 0;
  private pollingActive = false;
  /** Cached `0xF3` HD analog probe state: `false` = use `0x05`, `null` = probe `0xF3`, `true` = use `0xF3`. */
  private hdAnalogSupported: boolean | null = false;

  constructor(queueOrTransport: HidCommandQueue | HidTransport) {
    this.queue =
      queueOrTransport instanceof HidCommandQueue
        ? queueOrTransport
        : new HidCommandQueue(queueOrTransport);
  }

  withExclusiveLock<T>(fn: () => Promise<T>): Promise<T> {
    return this.queue.withExclusiveLock(fn);
  }

  get isPolling(): boolean {
    return this.pollingActive;
  }

  getMetadata(): LibhmkMetadata {
    return getLibhmkMetadata();
  }

  private async xferExpect(req: readonly number[], label: string, timeoutMs = 1500): Promise<Uint8Array> {
    const expectedCmd = req[0];
    const reply = await this.queue.transact(req, {
      timeoutMs,
      label,
      match: (r) => r.length >= 1 && (r[0] === expectedCmd || r[0] === LIBHMK_CMD.UNKNOWN),
    });
    if (reply[0] !== expectedCmd) {
      throw new Error(`${label} rejected (0x${reply[0].toString(16).padStart(2, '0').toUpperCase()})`);
    }
    return reply;
  }

  private async xferOpt(req: readonly number[], label: string, timeoutMs = 1500): Promise<Uint8Array | null> {
    const expectedCmd = req[0];
    const reply = await this.queue.transact(req, {
      timeoutMs,
      label,
      match: (r) => r.length >= 1 && (r[0] === expectedCmd || r[0] === LIBHMK_CMD.UNKNOWN),
    });
    if (reply[0] === LIBHMK_CMD.UNKNOWN) {
      return null;
    }
    if (reply[0] !== expectedCmd) {
      throw new Error(`${label} rejected (0x${reply[0].toString(16).padStart(2, '0').toUpperCase()})`);
    }
    return reply;
  }

  private async readChunkedBytes(
    cmd: number,
    profile: number,
    total: number,
    label: string,
  ): Promise<Uint8Array> {
    const raw = new Uint8Array(total);
    let off = 0;
    while (off < total) {
      const rep = await this.xferExpect(
        [cmd, profile, off & 0xff, (off >>> 8) & 0xff, 0],
        `${label}(p=${profile}, off=${off})`,
      );
      if (rep.length < 2) {
        throw new Error(`Short ${label} reply (${rep.length} < 2) at offset ${off}`);
      }
      const declaredLen = rep[1];
      const n = Math.min(declaredLen, total - off, 62);
      if (n <= 0) {
        throw new Error(`${label} returned empty chunk at offset ${off}`);
      }
      if (rep.length < 2 + n) {
        throw new Error(`Short ${label} chunk (${rep.length} < ${2 + n}) at offset ${off}`);
      }
      raw.set(rep.subarray(2, 2 + n), off);
      off += n;
    }
    return raw;
  }

  async getFirmwareVersion(): Promise<number> {
    const rep = await this.xferExpect([LIBHMK_CMD.FIRMWARE_VERSION], 'firmware_version');
    return decodeFirmwareVersion(rep);
  }

  async getProfile(): Promise<number> {
    const rep = await this.xferExpect([LIBHMK_CMD.GET_PROFILE], 'get_profile');
    if (rep.length < 2) {
      throw new Error(`Short CMD_GET_PROFILE reply (${rep.length} < 2)`);
    }
    return rep[1];
  }

  async getOptions(): Promise<LibhmkOptions> {
    const rep = await this.xferExpect([LIBHMK_CMD.GET_OPTIONS], 'get_options');
    return decodeOptionsReply(rep);
  }

  async getKeymap(profile: number, layer: number): Promise<number[]> {
    const rep = await this.xferExpect(
      [LIBHMK_CMD.GET_KEYMAP, profile, layer, 0, 0],
      `get_keymap(p=${profile}, l=${layer})`,
    );
    if (rep.length < 1 + LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(
        `Short CMD_GET_KEYMAP reply (${rep.length} < ${1 + LIBHMK_LIMITS.NUM_KEYS})`,
      );
    }
    return Array.from(rep.subarray(1, 1 + LIBHMK_LIMITS.NUM_KEYS));
  }

  async getActuationMap(profile: number): Promise<LibhmkActuation[]> {
    const out: LibhmkActuation[] = [];
    for (const [offset, count] of KEY_CAL_CHUNKS) {
      const rep = await this.xferExpect(
        [LIBHMK_CMD.GET_ACTUATION_MAP, profile, offset, 0],
        `get_actuation_map(p=${profile}, off=${offset})`,
      );
      for (let i = 0; i < count; i++) {
        out.push(decodeActuation(rep, 1 + i * 4));
      }
    }
    return out;
  }

  /**
   * Read v2.15+ ACT2 high-resolution per-key actuation (`0xF1`, 0.005 mm units).
   * Returns `null` cleanly when older firmware (`<= v2.14`) replies `0xFF` or has no valid entries.
   */
  async getActuationHdMap(profile: number): Promise<LibhmkActuationHd[] | null> {
    const out: LibhmkActuationHd[] = [];
    for (let idx = 0; idx < KEY_CAL_CHUNKS.length; idx++) {
      const [offset, count] = KEY_CAL_CHUNKS[idx];
      const rep = await this.xferOpt(
        [LIBHMK_CMD.GET_ACTUATION_HD, profile, offset],
        `get_actuation_hd(p=${profile}, off=${offset})`,
      );
      if (!rep) return null;
      const decoded = decodeActuationHdChunk(rep, count);
      if (idx === 0 && !decoded.anyValid) {
        return null;
      }
      out.push(...decoded.entries);
    }
    return out;
  }

  async getAdvancedKeys(profile: number): Promise<LibhmkAdvancedKey[]> {
    const total = LIBHMK_LIMITS.NUM_ADVANCED_KEYS * LIBHMK_LIMITS.ADV_KEY_WIRE_LEN;
    const raw = await this.readChunkedBytes(
      LIBHMK_CMD.GET_ADVANCED_KEYS,
      profile,
      total,
      'get_advanced_keys',
    );
    const out: LibhmkAdvancedKey[] = [];
    for (let i = 0; i < LIBHMK_LIMITS.NUM_ADVANCED_KEYS; i++) {
      out.push(decodeAdvancedKey(raw, i * LIBHMK_LIMITS.ADV_KEY_WIRE_LEN));
    }
    return out;
  }

  async getMacros(profile: number): Promise<LibhmkMacroNode[]> {
    const total = LIBHMK_LIMITS.NUM_MACRO_NODES * LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN;
    const raw = await this.readChunkedBytes(LIBHMK_CMD.GET_MACROS, profile, total, 'get_macros');
    const out: LibhmkMacroNode[] = [];
    for (let i = 0; i < LIBHMK_LIMITS.NUM_MACRO_NODES; i++) {
      out.push(decodeMacroNode(raw, i * LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN));
    }
    return out;
  }

  async getGamepadButtons(profile: number): Promise<number[]> {
    const rep = await this.xferExpect(
      [LIBHMK_CMD.GET_GAMEPAD_BUTTONS, profile, 0, 0],
      `get_gamepad_buttons(p=${profile})`,
    );
    if (rep.length < 1 + LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(
        `Short CMD_GET_GAMEPAD_BUTTONS reply (${rep.length} < ${1 + LIBHMK_LIMITS.NUM_KEYS})`,
      );
    }
    return Array.from(rep.subarray(1, 1 + LIBHMK_LIMITS.NUM_KEYS));
  }

  async getGamepadOptions(profile: number): Promise<LibhmkGamepadOptions> {
    const rep = await this.xferExpect(
      [LIBHMK_CMD.GET_GAMEPAD_OPTIONS, profile],
      `get_gamepad_options(p=${profile})`,
    );
    return decodeGamepadOptions(rep, 1);
  }

  async getRgbState(): Promise<LibhmkRgbGlobalState | null> {
    const rep = await this.xferOpt([LIBHMK_CMD.RGB_GET_STATE], 'rgb_get_state');
    return rep ? decodeRgbGlobalState(rep, 1) : null;
  }

  async getRgbLayer(idx: number): Promise<LibhmkRgbLayer> {
    const rep = await this.xferExpect(
      [LIBHMK_CMD.RGB_GET_LAYER, idx],
      `rgb_get_layer(${idx})`,
    );
    return decodeRgbLayer(rep, 1);
  }

  async getRgbPerKey(): Promise<RgbColor[]> {
    const out: RgbColor[] = [];
    for (const [offset, count] of RGB_PER_KEY_CHUNKS) {
      const rep = await this.xferExpect(
        [LIBHMK_CMD.RGB_GET_PER_KEY, offset, count],
        `rgb_get_per_key(${offset}, ${count})`,
      );
      if (rep.length < 1 + count * 3) {
        throw new Error(
          `Short CMD_RGB_GET_PER_KEY reply (${rep.length} < ${1 + count * 3})`,
        );
      }
      for (let i = 0; i < count; i++) {
        const b = 1 + i * 3;
        out.push({ r: rep[b], g: rep[b + 1], b: rep[b + 2] });
      }
    }
    return out;
  }

  async getRgbIndicators(): Promise<LibhmkRgbIndicators | null> {
    const rep = await this.xferOpt([LIBHMK_CMD.RGB_GET_INDICATORS], 'rgb_get_indicators');
    return rep ? decodeRgbIndicators(rep, 1) : null;
  }

  async getSwitchTypes(): Promise<number[] | null> {
    const rep = await this.xferOpt([LIBHMK_CMD.GET_SWITCH_TYPES], 'get_switch_types');
    return rep ? decodeSwitchTypesReply(rep) : null;
  }

  /**
   * Read v2.11+ live MCU & PCB analog health snapshot (`0xEE`).
   * Returns `null` cleanly when older firmware (`<= v2.10`) replies with `CMD_UNKNOWN (0xFF)`.
   */
  async getHealth(): Promise<BoardHealth | null> {
    const rep = await this.xferOpt([LIBHMK_CMD.GET_HEALTH], 'get_health');
    return rep ? decodeHealthReply(rep) : null;
  }

  /**
   * Read v2.14+ Anti-Touch & Hyper-Tachyon priority-key config (`0xEF`).
   * Returns `null` cleanly when older firmware (`<= v2.13`) replies with `CMD_UNKNOWN (0xFF)`.
   */
  async getPerfConfig(): Promise<LibhmkPerfConfig | null> {
    const rep = await this.xferOpt([LIBHMK_CMD.GET_PERF_CONFIG], 'get_perf_config');
    return rep ? decodePerfConfigReply(rep) : null;
  }

  /**
   * Sample `0xEE` health twice over `windowMs` (clamped to `50..=2000` ms)
   * under `withExclusiveLock` to compute the live MCU analog scan rate in Hz
   * from `((h2.frameSeq - h1.frameSeq) >>> 0) / dtSec`.
   */
  async measureHealth(windowMs = 200): Promise<BoardHealthMeasurement | null> {
    const clampedMs = Math.max(50, Math.min(2000, Math.round(windowMs)));
    return await this.queue.withExclusiveLock(async () => {
      const h1 = await this.getHealth();
      if (!h1) return null;
      const t1 = performance.now();
      await new Promise<void>((resolve) => setTimeout(resolve, clampedMs));
      const h2 = await this.getHealth();
      if (!h2) return null;
      const dtSec = (performance.now() - t1) / 1000;
      const df = (h2.frameSeq - h1.frameSeq) >>> 0;
      const scanHz = dtSec > 0.01 && df > 0 ? df / dtSec : null;
      return { health: h2, scanHz };
    });
  }

  async getKeyCalibration(): Promise<LibhmkKeyCalInfo[] | null> {
    const out: LibhmkKeyCalInfo[] = [];
    for (const [offset, count] of KEY_CAL_CHUNKS) {
      const rep = await this.xferOpt(
        [LIBHMK_CMD.GET_KEY_CALIBRATION, offset],
        `get_key_calibration(off=${offset})`,
      );
      if (!rep) {
        return null;
      }
      out.push(...decodeKeyCalChunk(rep, count));
    }
    return out;
  }

  async getAnalogInfo(travelMm = 4.0): Promise<AnalogKeySample[]> {
    const out: AnalogKeySample[] = [];
    for (const offset of ANALOG_OFFSETS) {
      const rep = await this.xferExpect([LIBHMK_CMD.ANALOG_INFO, offset], 'analog_info', 800);
      out.push(...decodeAnalogChunk(rep, offset, travelMm));
    }
    return out;
  }

  /**
   * Read v2.15+ 1-micrometer live key travel (`0xF3` `CMD_ANALOG_INFO_HD`).
   * Returns `null` cleanly if firmware (`<= v2.14`) replies `CMD_UNKNOWN (0xFF)`.
   */
  async getAnalogInfoHd(travelMm = 4.0): Promise<AnalogKeySample[] | null> {
    const out: AnalogKeySample[] = [];
    for (const [offset] of KEY_CAL_CHUNKS) {
      const rep = await this.xferOpt([LIBHMK_CMD.ANALOG_INFO_HD, offset], 'analog_info_hd', 800);
      if (!rep) return null;
      out.push(...decodeAnalogHdChunk(rep, offset, travelMm));
    }
    return out;
  }

  /**
   * Reads a complete read-only snapshot of the connected Custom `libhmk`
   * keyboard matching `LibhmkDevice::read_status()` in `src/libhmk.rs`.
   * Acquires `withExclusiveLock` so 60 Hz depth polling pauses cleanly during load.
   */
  async readStatus(options?: { flashedReleaseHint?: string | null }): Promise<LibhmkStatus> {
    return await this.queue.withExclusiveLock(async () => {
      const version = await this.getFirmwareVersion();
      const profile = await this.getProfile();
      const optionsVal = await this.getOptions();

      const keymaps: number[][] = [];
      for (let layer = 0; layer < LIBHMK_LIMITS.NUM_LAYERS; layer++) {
        keymaps.push(await this.getKeymap(profile, layer));
      }
      const actuation = await this.getActuationMap(profile);
      const actuationHd = await this.getActuationHdMap(profile);
      this.hdAnalogSupported = actuationHd !== null ? null : false;
      const advancedKeys = await this.getAdvancedKeys(profile);
      const macros = await this.getMacros(profile);
      const gamepadButtons = await this.getGamepadButtons(profile);
      const gamepadOptions = await this.getGamepadOptions(profile);

      const rgb = await this.getRgbState();
      const rgbLayers: LibhmkRgbLayer[] = [];
      let rgbPerKey: RgbColor[] = [];
      let indicators: LibhmkRgbIndicators | null = null;
      if (rgb) {
        for (let i = 0; i < LIBHMK_LIMITS.RGB_MAX_LAYERS; i++) {
          rgbLayers.push(await this.getRgbLayer(i));
        }
        rgbPerKey = await this.getRgbPerKey();
        indicators = await this.getRgbIndicators();
      }
      const keyCal = await this.getKeyCalibration();
      const switchTypes = await this.getSwitchTypes();
      const health = await this.getHealth();
      const perfConfig = await this.getPerfConfig();
      const detected = detectCustomReleaseVersion(
        { version, rgb, keyCal, indicators, switchTypes, health, perfConfig, actuationHd },
        options?.flashedReleaseHint,
      );

      return {
        version,
        versionString: detected.releaseVersion,
        protocolVersion: detected.protocolVersion,
        profile,
        metadata: getLibhmkMetadata(),
        options: optionsVal,
        keymaps,
        actuation,
        actuationHd,
        advancedKeys,
        macros,
        gamepadButtons,
        gamepadOptions,
        rgb,
        rgbLayers,
        rgbPerKey,
        indicators,
        keyCal,
        switchTypes,
        health,
        measuredScanHz: null,
        perfConfig,
      };
    });
  }

  /**
   * Sends `CMD_BOOTLOADER (0x02)` to jump Custom `libhmk` (`373B:1123`) into
   * the DuckBread IAP Bootloader (`373B:210D`) for updates or Stock revert.
   * Stops live polling and ignores the expected immediate USB disconnect.
   */
  async rebootToBootloader(): Promise<void> {
    this.stopDepthPolling();
    await this.queue.withExclusiveLock(async () => {
      await this.queue.sendNoReply([LIBHMK_CMD.BOOTLOADER], {
        ignoreDisconnectError: true,
        label: 'libhmk rebootToBootloader (0x02)',
      });
    });
  }

  /** Sends `CMD_REBOOT (0x01)` to perform a clean MCU reboot. */
  async reboot(): Promise<void> {
    this.stopDepthPolling();
    await this.queue.withExclusiveLock(async () => {
      await this.queue.sendNoReply([LIBHMK_CMD.REBOOT], {
        ignoreDisconnectError: true,
        label: 'libhmk reboot (0x01)',
      });
    });
  }

  /**
   * Starts non-overlapping ~60 Hz live 61-key analog press-depth polling.
   * Automatically skips HID traffic whenever `queue.pollingPaused` is active
   * (e.g., during `withExclusiveLock`).
   */
  startDepthPolling(
    onSample: (samples: AnalogKeySample[]) => void,
    options: DepthPollingOptions = {},
  ): void {
    this.stopDepthPolling();
    const intervalMs = Math.max(8, options.intervalMs ?? 16);
    const travelMm = options.travelMm ?? 4.0;
    if (options.preferHdAnalog === true && this.hdAnalogSupported === false) {
      this.hdAnalogSupported = null;
    } else if (options.preferHdAnalog === false) {
      this.hdAnalogSupported = false;
    }
    const gen = ++this.pollGeneration;
    this.pollingActive = true;

    const tick = async () => {
      if (!this.pollingActive || gen !== this.pollGeneration) {
        return;
      }
      const startedAt = Date.now();
      if (!this.queue.pollingPaused) {
        try {
          let samples: AnalogKeySample[] | null = null;
          if (this.hdAnalogSupported !== false) {
            samples = await this.getAnalogInfoHd(travelMm);
            if (samples !== null) {
              this.hdAnalogSupported = true;
            } else {
              this.hdAnalogSupported = false;
            }
          }
          if (samples === null) {
            samples = await this.getAnalogInfo(travelMm);
          }
          if (!this.pollingActive || gen !== this.pollGeneration) {
            return;
          }
          onSample(samples);
        } catch (err) {
          if (!this.pollingActive || gen !== this.pollGeneration) {
            return;
          }
          options.onError?.(err instanceof Error ? err : new Error(String(err)));
        }
      }
      if (!this.pollingActive || gen !== this.pollGeneration) {
        return;
      }
      const elapsed = Date.now() - startedAt;
      const delay = this.queue.pollingPaused ? Math.max(intervalMs, 25) : Math.max(1, intervalMs - elapsed);
      this.pollTimer = setTimeout(() => {
        void tick();
      }, delay);
    };

    void tick();
  }

  /** Stops live 60 Hz depth polling and cancels any scheduled tick. */
  stopDepthPolling(): void {
    this.pollingActive = false;
    this.pollGeneration += 1;
    if (this.pollTimer !== null) {
      clearTimeout(this.pollTimer);
      this.pollTimer = null;
    }
  }

  // -------------------------------------------------------------------------
  // Write & Calibration Commands (100% parity with `src/libhmk.rs`)
  // -------------------------------------------------------------------------

  private async writeChunkedU16(
    cmd: number,
    profile: number,
    byteOff: number,
    payload: Uint8Array,
    label: string,
  ): Promise<void> {
    if (payload.length === 0 || 5 + payload.length > 64) {
      throw new Error(`${label}: chunk payload length ${payload.length} out of range`);
    }
    const req = new Uint8Array(5 + payload.length);
    req[0] = cmd;
    req[1] = profile & 0xff;
    req[2] = byteOff & 0xff;
    req[3] = (byteOff >>> 8) & 0xff;
    req[4] = payload.length & 0xff;
    req.set(payload, 5);
    await this.xferExpect(Array.from(req), label);
  }

  async setOptions(opts: LibhmkOptions): Promise<void> {
    const b = encodeOptionsBytes(opts);
    await this.xferExpect([LIBHMK_CMD.SET_OPTIONS, b[0], b[1]], 'set_options');
  }

  async setProfile(profile: number): Promise<void> {
    if (!Number.isInteger(profile) || profile < 0 || profile >= LIBHMK_LIMITS.NUM_PROFILES) {
      throw new Error(`Profile ${profile} out of range (0..${LIBHMK_LIMITS.NUM_PROFILES})`);
    }
    await this.xferExpect([LIBHMK_CMD.SET_PROFILE, profile], `set_profile(${profile})`);
  }

  async resetProfile(profile: number): Promise<void> {
    if (!Number.isInteger(profile) || profile < 0 || profile >= LIBHMK_LIMITS.NUM_PROFILES) {
      throw new Error(`Profile ${profile} out of range (0..${LIBHMK_LIMITS.NUM_PROFILES})`);
    }
    await this.xferExpect([LIBHMK_CMD.RESET_PROFILE, profile], `reset_profile(${profile})`);
  }

  async duplicateProfile(dst: number, src: number): Promise<void> {
    if (
      !Number.isInteger(dst) ||
      !Number.isInteger(src) ||
      dst < 0 ||
      dst >= LIBHMK_LIMITS.NUM_PROFILES ||
      src < 0 ||
      src >= LIBHMK_LIMITS.NUM_PROFILES
    ) {
      throw new Error(`Profile index out of range (dst=${dst}, src=${src})`);
    }
    await this.xferExpect(
      [LIBHMK_CMD.DUPLICATE_PROFILE, dst, src],
      `duplicate_profile(${dst} <- ${src})`,
    );
  }

  async setKeymapRange(
    profile: number,
    layer: number,
    offset: number,
    slice: readonly number[],
  ): Promise<void> {
    if (slice.length === 0 || slice.length > 59 || offset + slice.length > LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`set_keymap_range(off=${offset}, len=${slice.length}) out of range`);
    }
    const req = [LIBHMK_CMD.SET_KEYMAP, profile & 0xff, layer & 0xff, offset & 0xff, slice.length];
    for (const kc of slice) {
      req.push(kc & 0xff);
    }
    await this.xferExpect(req, `set_keymap(p=${profile}, l=${layer}, off=${offset})`);
  }

  async setKeymap(
    profile: number,
    layer: number,
    keys: readonly number[],
    prev?: readonly number[] | null,
  ): Promise<void> {
    validateKeymapSpBoot(prev, keys);
    await this.setKeymapRange(profile, layer, 0, keys.slice(0, 59));
    await this.setKeymapRange(profile, layer, 59, keys.slice(59, 61));
  }

  async setActuationRange(
    profile: number,
    offset: number,
    slice: readonly LibhmkActuation[],
  ): Promise<void> {
    if (slice.length === 0 || slice.length > 15 || offset + slice.length > LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`set_actuation_range(off=${offset}, len=${slice.length}) out of range`);
    }
    const req = [LIBHMK_CMD.SET_ACTUATION_MAP, profile & 0xff, offset & 0xff, slice.length];
    for (const act of slice) {
      const wire = encodeActuation(act);
      req.push(wire[0], wire[1], wire[2], wire[3]);
    }
    await this.xferExpect(req, `set_actuation_map(p=${profile}, off=${offset})`);
  }

  async setActuationMap(profile: number, map: readonly LibhmkActuation[]): Promise<void> {
    if (map.length !== LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`Actuation map length ${map.length} invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
    }
    for (const [offset, count] of KEY_CAL_CHUNKS) {
      await this.setActuationRange(profile, offset, map.slice(offset, offset + count));
    }
  }

  /**
   * Write v2.15+ ACT2 high-resolution per-key actuation range (`0xF2`, 1..15 keys).
   * Firmware auto-projects legacy `eeconfig` so no redundant `0x83` write is needed.
   */
  async setActuationHdRange(
    profile: number,
    offset: number,
    slice: readonly LibhmkActuationHd[],
  ): Promise<void> {
    const req = encodeSetActuationHdRange(profile, offset, slice);
    await this.xferExpect(Array.from(req), `set_actuation_hd(p=${profile}, off=${offset})`);
  }

  async setActuationHdMap(profile: number, map: readonly LibhmkActuationHd[]): Promise<void> {
    if (map.length !== LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(
        `ACT2 actuation map length ${map.length} invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`,
      );
    }
    for (const [offset, count] of KEY_CAL_CHUNKS) {
      await this.setActuationHdRange(profile, offset, map.slice(offset, offset + count));
    }
  }

  async setAdvancedKeysRange(
    profile: number,
    startSlot: number,
    slots: readonly LibhmkAdvancedKey[],
  ): Promise<void> {
    if (
      slots.length === 0 ||
      slots.length > 4 ||
      startSlot + slots.length > LIBHMK_LIMITS.NUM_ADVANCED_KEYS
    ) {
      throw new Error(`set_advanced_keys_range(slot=${startSlot}, len=${slots.length}) out of range`);
    }
    const payload = new Uint8Array(slots.length * LIBHMK_LIMITS.ADV_KEY_WIRE_LEN);
    for (let i = 0; i < slots.length; i++) {
      validateAdvancedKeySpBoot(slots[i]);
      payload.set(encodeAdvancedKey(slots[i]), i * LIBHMK_LIMITS.ADV_KEY_WIRE_LEN);
    }
    await this.writeChunkedU16(
      LIBHMK_CMD.SET_ADVANCED_KEYS,
      profile,
      startSlot * LIBHMK_LIMITS.ADV_KEY_WIRE_LEN,
      payload,
      `set_advanced_keys_range(p=${profile}, slot=${startSlot})`,
    );
  }

  async setAdvancedKey(profile: number, slot: number, ak: LibhmkAdvancedKey): Promise<void> {
    if (!Number.isInteger(slot) || slot < 0 || slot >= LIBHMK_LIMITS.NUM_ADVANCED_KEYS) {
      throw new Error(`Advanced key slot ${slot} out of range`);
    }
    await this.setAdvancedKeysRange(profile, slot, [ak]);
  }

  async setMacrosRange(
    profile: number,
    startNode: number,
    nodes: readonly LibhmkMacroNode[],
  ): Promise<void> {
    if (
      nodes.length === 0 ||
      nodes.length > 14 ||
      startNode + nodes.length > LIBHMK_LIMITS.NUM_MACRO_NODES
    ) {
      throw new Error(`set_macros_range(node=${startNode}, len=${nodes.length}) out of range`);
    }
    const payload = new Uint8Array(nodes.length * LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN);
    for (let i = 0; i < nodes.length; i++) {
      validateMacroNodeSpBoot(nodes[i]);
      payload.set(encodeMacroNode(nodes[i]), i * LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN);
    }
    await this.writeChunkedU16(
      LIBHMK_CMD.SET_MACROS,
      profile,
      startNode * LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN,
      payload,
      `set_macros(p=${profile}, node=${startNode})`,
    );
  }

  async setMacros(profile: number, nodes: readonly LibhmkMacroNode[]): Promise<void> {
    if (nodes.length !== LIBHMK_LIMITS.NUM_MACRO_NODES) {
      throw new Error(`Macros length ${nodes.length} invalid (expected ${LIBHMK_LIMITS.NUM_MACRO_NODES})`);
    }
    for (let start = 0; start < nodes.length; start += 14) {
      await this.setMacrosRange(profile, start, nodes.slice(start, start + 14));
    }
  }

  async setGamepadButtonsRange(
    profile: number,
    offset: number,
    slice: readonly number[],
  ): Promise<void> {
    if (slice.length === 0 || slice.length > 60 || offset + slice.length > LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`set_gamepad_buttons_range(off=${offset}, len=${slice.length}) out of range`);
    }
    const req = [LIBHMK_CMD.SET_GAMEPAD_BUTTONS, profile & 0xff, offset & 0xff, slice.length];
    for (const btn of slice) {
      req.push(btn & 0xff);
    }
    await this.xferExpect(req, `set_gamepad_buttons(p=${profile}, off=${offset})`);
  }

  async setGamepadButtons(profile: number, buttons: readonly number[]): Promise<void> {
    if (buttons.length !== LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`Gamepad buttons length ${buttons.length} invalid`);
    }
    await this.setGamepadButtonsRange(profile, 0, buttons.slice(0, 60));
    await this.setGamepadButtonsRange(profile, 60, buttons.slice(60, 61));
  }

  async setGamepadOptions(profile: number, opts: LibhmkGamepadOptions): Promise<void> {
    const wire = encodeGamepadOptions(opts);
    await this.xferExpect(
      [LIBHMK_CMD.SET_GAMEPAD_OPTIONS, profile & 0xff, ...Array.from(wire)],
      `set_gamepad_options(p=${profile})`,
    );
  }

  async setRgbState(st: LibhmkRgbGlobalState): Promise<void> {
    const wire = encodeRgbGlobalState(st);
    await this.xferExpect([LIBHMK_CMD.RGB_SET_STATE, ...Array.from(wire)], 'rgb_set_state');
  }

  async setRgbLayer(idx: number, layer: LibhmkRgbLayer): Promise<void> {
    const wire = encodeRgbLayer(layer);
    await this.xferExpect(
      [LIBHMK_CMD.RGB_SET_LAYER, idx & 0xff, ...Array.from(wire)],
      `rgb_set_layer(${idx})`,
    );
  }

  async setRgbPerKeyRange(offset: number, colors: readonly RgbColor[]): Promise<void> {
    if (
      colors.length === 0 ||
      colors.length > 20 ||
      offset + colors.length > LIBHMK_LIMITS.RGB_LED_COUNT
    ) {
      throw new Error(`rgb_set_per_key_range(off=${offset}, len=${colors.length}) out of range`);
    }
    const req = [LIBHMK_CMD.RGB_SET_PER_KEY, offset & 0xff, colors.length];
    for (const c of colors) {
      req.push(c.r & 0xff, c.g & 0xff, c.b & 0xff);
    }
    await this.xferExpect(req, `rgb_set_per_key(${offset}, ${colors.length})`);
  }

  async setRgbPerKey(colors: readonly RgbColor[]): Promise<void> {
    if (colors.length !== LIBHMK_LIMITS.RGB_LED_COUNT) {
      throw new Error(`RGB per-key length ${colors.length} invalid`);
    }
    for (const [offset, count] of RGB_PER_KEY_CHUNKS) {
      await this.setRgbPerKeyRange(offset, colors.slice(offset, offset + count));
    }
  }

  async applyRgbPreset(presetId: number): Promise<void> {
    await this.xferExpect([LIBHMK_CMD.RGB_APPLY_PRESET, presetId & 0xff], `rgb_apply_preset(${presetId})`);
  }

  async setRgbIndicators(ind: LibhmkRgbIndicators): Promise<void> {
    const wire = encodeRgbIndicators(ind);
    await this.xferExpect([LIBHMK_CMD.RGB_SET_INDICATORS, ...Array.from(wire)], 'rgb_set_indicators');
  }

  /**
   * Write v2.10+ onboard per-key physical switch types (`0xED`).
   * Sanitizes each slot (`3..9`, else `4`) before transmitting.
   * Callers performing standalone writes may wrap with `withExclusiveLock()`.
   */
  async setSwitchTypes(types: readonly number[]): Promise<void> {
    const req = encodeSwitchTypesRequest(types);
    await this.xferExpect(Array.from(req), 'set_switch_types');
  }

  /**
   * Write v2.14+ Anti-Touch & Hyper-Tachyon priority-key config (`0xF0`).
   * Callers performing standalone writes may wrap with `withExclusiveLock()`.
   */
  async setPerfConfig(cfg: LibhmkPerfConfig): Promise<void> {
    const req = encodeSetPerfConfigRequest(cfg);
    await this.xferExpect(Array.from(req), 'set_perf_config');
  }

  /**
   * Re-sample resting Hall-effect baselines on-MCU (~500 ms blocking with WDT feeds).
   * Always acquires `withExclusiveLock` so 60 Hz depth polling pauses cleanly.
   */
  async recalibrate(): Promise<void> {
    await this.queue.withExclusiveLock(async () => {
      await this.xferExpect([LIBHMK_CMD.RECALIBRATE], 'recalibrate', 2500);
    });
  }

  /**
   * Persist learned per-key bottom-out thresholds to wear-leveled flash (`0x0F`).
   * Always acquires `withExclusiveLock`.
   */
  async saveCalibrationThreshold(): Promise<void> {
    await this.queue.withExclusiveLock(async () => {
      await this.xferExpect(
        [LIBHMK_CMD.SAVE_CALIBRATION_THRESHOLD],
        'save_calibration_threshold',
        2000,
      );
    });
  }

  /**
   * Reset bottom-out & resting calibration strictly for the listed 0-indexed keys (`0xE8`).
   * Returns `false` gracefully if firmware does not implement `0xE8` (`0xFF`).
   */
  async resetKeyCalibration(keys: readonly number[]): Promise<boolean> {
    const packet = buildResetKeyCalPacket(keys);
    return await this.queue.withExclusiveLock(async () => {
      const rep = await this.xferOpt(Array.from(packet), 'reset_key_calibration', 2000);
      return rep !== null;
    });
  }
}
