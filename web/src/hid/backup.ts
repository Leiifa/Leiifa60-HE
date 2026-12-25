/**
 * 4-Profile JSON Backup & Restore for Custom `libhmk` (`373B:1123`) matching
 * `LibhmkBackup` in `d:\Madlions\src\libhmk.rs` 100%, plus optional Web Studio
 * local preferences (`local_prefs`) so profile nicknames, per-key switch travel,
 * accent color, and board finish travel cleanly with backups.
 */

import { ACT2_LIMITS, LIBHMK_LIMITS, PERF_MAX_PRIORITY_MUXES } from './constants';
import {
  cloneLibhmkStatus,
  computeDraftDiff,
  countUsedMacroNodes,
  type ApplyDiffProgress,
} from './draft';
import {
  detectCustomReleaseVersion,
  getLibhmkMetadata,
  RGB_BASE_MODES,
  supportsActuationHd,
  supportsTournamentSafe,
  type LibhmkActuation,
  type LibhmkActuationHd,
  type LibhmkAdvancedKey,
  type LibhmkClient,
  type LibhmkGamepadOptions,
  type LibhmkOptions,
  type LibhmkPerfConfig,
  type LibhmkRgbGlobalState,
  type LibhmkRgbIndicators,
  type LibhmkRgbLayer,
  type LibhmkStatus,
  type RgbColor,
} from './libhmk';
import {
  LIBHMK_KC_SP_BOOT,
  actuationHdFromLegacy,
  changedRanges,
  computeRgbIndicatorsFlags,
  countPriorityMuxes,
  keysToPriorityMaskBigInt,
  priorityMaskBigIntToKeys,
  sanitizePriorityKeys,
  sanitizeSwitchType,
  validateAdvancedKeySpBoot,
  validateKeymapSpBoot,
  validateMacroNodeSpBoot,
} from './libhmkWrite';
import { normalizeLocalPrefs, type StudioLocalPrefs } from './localPrefs';

export const LIBHMK_BACKUP_FORMAT_VERSION = 1;
export const LIBHMK_BACKUP_KIND = 'custom-libhmk';

/** Wire-compatible serde JSON types matching `src/libhmk.rs` (`snake_case` fields). */
export interface LibhmkBackupActuation {
  actuation_point: number;
  rt_down: number;
  rt_up: number;
  continuous: boolean;
}

/** v2.15+ ACT2 0.005 mm high-resolution actuation backup entry (matching `ActuationHd` in `src/libhmk.rs`). */
export interface LibhmkBackupActuationHd {
  act_5um: number;
  rt_down_5um: number;
  rt_up_5um: number;
  continuous: boolean;
}

export type LibhmkBackupAdvancedKeyData =
  | 'None'
  | { NullBind: { secondary_key: number; behavior: number; bottom_out_point: number } }
  | { Dks: { keycodes: [number, number, number, number]; bitmap: [number, number, number, number]; bottom_out_point: number } }
  | { TapHold: { tap_keycode: number; hold_keycode: number; tapping_term: number; hold_on_other_key_press: boolean } }
  | { Toggle: { keycode: number; tapping_term: number } }
  | { Macro: { head: number } };

export interface LibhmkBackupAdvancedKey {
  layer: number;
  key: number;
  data: LibhmkBackupAdvancedKeyData;
}

export interface LibhmkBackupMacroNode {
  keycode: number;
  action: number;
  delay: number;
  next: number;
}

export interface LibhmkBackupGamepadOptions {
  analog_curve: [[number, number], [number, number], [number, number], [number, number]];
  keyboard_enabled: boolean;
  gamepad_override: boolean;
  square_joystick: boolean;
  snappy_joystick: boolean;
}

export interface LibhmkBackupOptions {
  xinput_enabled: boolean;
  high_polling_rate_enabled: boolean;
  raw_extra: number;
}

export interface LibhmkBackupRgbState {
  brightness: number;
  brightness_unlock: boolean;
  tachyon_mode: boolean;
  preset_id: number;
  base_mode: number;
  base_dir: number;
  base_color_a: RgbColor;
  base_color_b: RgbColor;
}

export interface LibhmkBackupRgbLayer {
  fx_type: number;
  blend: number;
  dir: number;
  speed: number;
  width: number;
  opacity: number;
  color_a: RgbColor;
  color_b: RgbColor;
}

export interface LibhmkBackupRgbIndicators {
  flags: number;
  caps_color: RgbColor;
  fn_layer_colors: [RgbColor, RgbColor, RgbColor];
  group_nav_color: RgbColor;
  group_fkey_color: RgbColor;
  group_media_color: RgbColor;
  group_sys_color: RgbColor;
}

export interface LibhmkProfileBackup {
  actuation: LibhmkBackupActuation[];
  actuation_hd?: LibhmkBackupActuationHd[] | null;
  keymaps: number[][];
  advanced_keys: LibhmkBackupAdvancedKey[];
  gamepad_buttons: number[];
  gamepad_options: LibhmkBackupGamepadOptions;
  macros?: LibhmkBackupMacroNode[];
}

export interface LibhmkBackupPerfConfig {
  anti_touch: boolean;
  hyper_tachyon: boolean;
  tournament_safe?: boolean;
  /** Lossless sorted priority key indices (`0..60`, max 8, <= 4 distinct muxes). */
  priority_keys?: number[];
  /** Optional `u64` bitmask (decimal/hex string or integer) for desktop-app interoperability. */
  priority_key_mask?: number | string;
}

export interface LibhmkBackup {
  format_version: number;
  kind: string;
  created_at: string;
  firmware_version: number;
  active_profile: number;
  options: LibhmkBackupOptions;
  macros: LibhmkBackupMacroNode[];
  profiles: LibhmkProfileBackup[];
  rgb: LibhmkBackupRgbState | null;
  rgb_layers: LibhmkBackupRgbLayer[];
  rgb_per_key: RgbColor[];
  rgb_indicators?: LibhmkBackupRgbIndicators | null;
  switch_types?: number[] | null;
  perf_config?: LibhmkBackupPerfConfig | null;
  /** Optional Web Studio local preferences (nicknames, switch travel, accent, finish). */
  local_prefs?: StudioLocalPrefs | null;
}

export interface LibhmkBackupValidationResult {
  readonly ok: boolean;
  readonly errors: string[];
  readonly warnings: string[];
  readonly summary: string;
  readonly backup: LibhmkBackup | null;
}

// ---------------------------------------------------------------------------
// Converters between camelCase TS runtime types and snake_case Rust JSON schema
// ---------------------------------------------------------------------------

function toBackupActuation(a: LibhmkActuation): LibhmkBackupActuation {
  return {
    actuation_point: a.actuationPoint,
    rt_down: a.rtDown,
    rt_up: a.rtUp,
    continuous: a.continuous,
  };
}

function fromBackupActuation(a: LibhmkBackupActuation): LibhmkActuation {
  return {
    actuationPoint: a.actuation_point,
    rtDown: a.rt_down,
    rtUp: a.rt_up,
    continuous: Boolean(a.continuous),
  };
}

function toBackupActuationHd(a: LibhmkActuationHd): LibhmkBackupActuationHd {
  return {
    act_5um: a.act5um,
    rt_down_5um: a.rtDown5um,
    rt_up_5um: a.rtUp5um,
    continuous: Boolean(a.continuous),
  };
}

function fromBackupActuationHd(a: LibhmkBackupActuationHd): LibhmkActuationHd {
  return {
    act5um: Math.max(
      ACT2_LIMITS.MIN_ACT_UNITS,
      Math.min(ACT2_LIMITS.MAX_UNITS, Math.round(a.act_5um)),
    ),
    rtDown5um: Math.max(0, Math.min(ACT2_LIMITS.MAX_UNITS, Math.round(a.rt_down_5um))),
    rtUp5um: Math.max(0, Math.min(ACT2_LIMITS.MAX_UNITS, Math.round(a.rt_up_5um))),
    continuous: Boolean(a.continuous),
  };
}

function toBackupAdvancedKey(ak: LibhmkAdvancedKey): LibhmkBackupAdvancedKey {
  let data: LibhmkBackupAdvancedKeyData;
  switch (ak.data.kind) {
    case 'none':
      data = 'None';
      break;
    case 'null_bind':
      data = {
        NullBind: {
          secondary_key: ak.data.secondaryKey,
          behavior: ak.data.behavior,
          bottom_out_point: ak.data.bottomOutPoint,
        },
      };
      break;
    case 'dks':
      data = {
        Dks: {
          keycodes: [...ak.data.keycodes] as [number, number, number, number],
          bitmap: [...ak.data.bitmap] as [number, number, number, number],
          bottom_out_point: ak.data.bottomOutPoint,
        },
      };
      break;
    case 'tap_hold':
      data = {
        TapHold: {
          tap_keycode: ak.data.tapKeycode,
          hold_keycode: ak.data.holdKeycode,
          tapping_term: ak.data.tappingTerm,
          hold_on_other_key_press: ak.data.holdOnOtherKeyPress,
        },
      };
      break;
    case 'toggle':
      data = {
        Toggle: {
          keycode: ak.data.keycode,
          tapping_term: ak.data.tappingTerm,
        },
      };
      break;
    case 'macro':
      data = { Macro: { head: ak.data.head } };
      break;
  }
  return { layer: ak.layer, key: ak.key, data };
}

function fromBackupAdvancedKey(ak: LibhmkBackupAdvancedKey): LibhmkAdvancedKey {
  const d = ak.data;
  if (d === 'None' || !d || typeof d !== 'object') {
    return { layer: ak.layer, key: ak.key, data: { kind: 'none' } };
  }
  if ('NullBind' in d) {
    return {
      layer: ak.layer,
      key: ak.key,
      data: {
        kind: 'null_bind',
        secondaryKey: d.NullBind.secondary_key,
        behavior: d.NullBind.behavior,
        bottomOutPoint: d.NullBind.bottom_out_point,
      },
    };
  }
  if ('Dks' in d) {
    return {
      layer: ak.layer,
      key: ak.key,
      data: {
        kind: 'dks',
        keycodes: [...d.Dks.keycodes] as [number, number, number, number],
        bitmap: [...d.Dks.bitmap] as [number, number, number, number],
        bottomOutPoint: d.Dks.bottom_out_point,
      },
    };
  }
  if ('TapHold' in d) {
    return {
      layer: ak.layer,
      key: ak.key,
      data: {
        kind: 'tap_hold',
        tapKeycode: d.TapHold.tap_keycode,
        holdKeycode: d.TapHold.hold_keycode,
        tappingTerm: d.TapHold.tapping_term,
        holdOnOtherKeyPress: Boolean(d.TapHold.hold_on_other_key_press),
      },
    };
  }
  if ('Toggle' in d) {
    return {
      layer: ak.layer,
      key: ak.key,
      data: {
        kind: 'toggle',
        keycode: d.Toggle.keycode,
        tappingTerm: d.Toggle.tapping_term,
      },
    };
  }
  if ('Macro' in d) {
    return { layer: ak.layer, key: ak.key, data: { kind: 'macro', head: d.Macro.head } };
  }
  return { layer: ak.layer, key: ak.key, data: { kind: 'none' } };
}

function toBackupGamepadOptions(g: LibhmkGamepadOptions): LibhmkBackupGamepadOptions {
  return {
    analog_curve: g.analogCurve.map(([x, y]) => [x, y]) as LibhmkBackupGamepadOptions['analog_curve'],
    keyboard_enabled: g.keyboardEnabled,
    gamepad_override: g.gamepadOverride,
    square_joystick: g.squareJoystick,
    snappy_joystick: g.snappyJoystick,
  };
}

function fromBackupGamepadOptions(g: LibhmkBackupGamepadOptions): LibhmkGamepadOptions {
  return {
    analogCurve: g.analog_curve.map(([x, y]) => [x, y]) as LibhmkGamepadOptions['analogCurve'],
    keyboardEnabled: Boolean(g.keyboard_enabled),
    gamepadOverride: Boolean(g.gamepad_override),
    squareJoystick: Boolean(g.square_joystick),
    snappyJoystick: Boolean(g.snappy_joystick),
  };
}

function toBackupPerfConfig(p: LibhmkPerfConfig): LibhmkBackupPerfConfig {
  const keys = sanitizePriorityKeys(p.priorityKeys, true);
  const mask = keysToPriorityMaskBigInt(keys);
  return {
    anti_touch: Boolean(p.antiTouch),
    hyper_tachyon: Boolean(p.hyperTachyon),
    tournament_safe: Boolean(p.tournamentSafe),
    priority_keys: keys,
    priority_key_mask: mask <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(mask) : mask.toString(10),
  };
}

function fromBackupPerfConfig(p: LibhmkBackupPerfConfig): LibhmkPerfConfig {
  let keys: number[] = [];
  if (Array.isArray(p.priority_keys)) {
    keys = sanitizePriorityKeys(p.priority_keys, true);
  } else if (typeof p.priority_key_mask === 'string' && p.priority_key_mask.trim()) {
    try {
      keys = sanitizePriorityKeys(priorityMaskBigIntToKeys(BigInt(p.priority_key_mask.trim())), true);
    } catch {
      keys = [];
    }
  } else if (
    typeof p.priority_key_mask === 'number' &&
    Number.isFinite(p.priority_key_mask) &&
    p.priority_key_mask >= 0
  ) {
    keys = sanitizePriorityKeys(priorityMaskBigIntToKeys(BigInt(Math.trunc(p.priority_key_mask))), true);
  }
  return {
    antiTouch: Boolean(p.anti_touch),
    hyperTachyon: Boolean(p.hyper_tachyon),
    tournamentSafe: Boolean(p.tournament_safe),
    priorityKeys: keys,
  };
}

function toBackupOptions(o: LibhmkOptions): LibhmkBackupOptions {
  return {
    xinput_enabled: o.xinputEnabled,
    high_polling_rate_enabled: o.highPollingRateEnabled,
    raw_extra: o.rawExtra,
  };
}

function fromBackupOptions(o: LibhmkBackupOptions): LibhmkOptions {
  return {
    xinputEnabled: Boolean(o.xinput_enabled),
    highPollingRateEnabled: Boolean(o.high_polling_rate_enabled),
    rawExtra: o.raw_extra ?? 0,
  };
}

function toBackupRgbState(r: LibhmkRgbGlobalState): LibhmkBackupRgbState {
  return {
    brightness: r.brightness,
    brightness_unlock: r.brightnessUnlock,
    tachyon_mode: r.tachyonMode,
    preset_id: r.presetId,
    base_mode: r.baseMode,
    base_dir: r.baseDir,
    base_color_a: { ...r.baseColorA },
    base_color_b: { ...r.baseColorB },
  };
}

function fromBackupRgbState(r: LibhmkBackupRgbState): LibhmkRgbGlobalState {
  return {
    brightness: r.brightness,
    brightnessUnlock: Boolean(r.brightness_unlock),
    tachyonMode: Boolean(r.tachyon_mode),
    presetId: r.preset_id,
    baseMode: r.base_mode,
    baseDir: r.base_dir,
    baseColorA: { ...r.base_color_a },
    baseColorB: { ...r.base_color_b },
  };
}

function toBackupRgbLayer(l: LibhmkRgbLayer): LibhmkBackupRgbLayer {
  return {
    fx_type: l.fxType,
    blend: l.blend,
    dir: l.dir,
    speed: l.speed,
    width: l.width,
    opacity: l.opacity,
    color_a: { ...l.colorA },
    color_b: { ...l.colorB },
  };
}

function fromBackupRgbLayer(l: LibhmkBackupRgbLayer): LibhmkRgbLayer {
  return {
    fxType: l.fx_type,
    blend: l.blend,
    dir: l.dir,
    speed: l.speed,
    width: l.width,
    opacity: l.opacity,
    colorA: { ...l.color_a },
    colorB: { ...l.color_b },
  };
}

function toBackupRgbIndicators(ind: LibhmkRgbIndicators): LibhmkBackupRgbIndicators {
  return {
    flags: computeRgbIndicatorsFlags(ind),
    caps_color: { ...ind.capsColor },
    fn_layer_colors: [
      { ...ind.fnLayerColors[0] },
      { ...ind.fnLayerColors[1] },
      { ...ind.fnLayerColors[2] },
    ],
    group_nav_color: { ...ind.groupNavColor },
    group_fkey_color: { ...ind.groupFkeyColor },
    group_media_color: { ...ind.groupMediaColor },
    group_sys_color: { ...ind.groupSysColor },
  };
}

function fromBackupRgbIndicators(ind: LibhmkBackupRgbIndicators): LibhmkRgbIndicators {
  const f = ind.flags & 0xff;
  return {
    flags: f,
    capsEnabled: (f & (1 << 0)) !== 0,
    fnEnabled: (f & (1 << 1)) !== 0,
    smartGroups: (f & (1 << 2)) !== 0,
    dimUnmapped: (f & (1 << 3)) !== 0,
    showInTachyon: (f & (1 << 4)) !== 0,
    activeProfileHighlight: (f & (1 << 5)) !== 0,
    capsColor: { ...ind.caps_color },
    fnLayerColors: [
      { ...ind.fn_layer_colors[0] },
      { ...ind.fn_layer_colors[1] },
      { ...ind.fn_layer_colors[2] },
    ],
    groupNavColor: { ...ind.group_nav_color },
    groupFkeyColor: { ...ind.group_fkey_color },
    groupMediaColor: { ...ind.group_media_color },
    groupSysColor: { ...ind.group_sys_color },
  };
}

// ---------------------------------------------------------------------------
// Backup builder, validator, summary, and draft loader
// ---------------------------------------------------------------------------

/** Builds a `LibhmkBackup` object from 4 `LibhmkStatus` snapshots + optional local prefs. */
export function buildLibhmkBackupFromProfiles(
  profilesStatus: readonly LibhmkStatus[],
  activeProfile: number,
  options: { createdAt?: string; localPrefs?: StudioLocalPrefs | null } = {},
): LibhmkBackup {
  if (profilesStatus.length !== LIBHMK_LIMITS.NUM_PROFILES) {
    throw new Error(`Expected ${LIBHMK_LIMITS.NUM_PROFILES} profiles, got ${profilesStatus.length}`);
  }
  const active = profilesStatus[activeProfile] ?? profilesStatus[0];
  const profiles: LibhmkProfileBackup[] = profilesStatus.map((st) => ({
    actuation: st.actuation.map(toBackupActuation),
    ...(supportsActuationHd(st)
      ? { actuation_hd: st.actuationHd!.map(toBackupActuationHd) }
      : {}),
    keymaps: st.keymaps.map((l) => [...l]),
    advanced_keys: st.advancedKeys.map(toBackupAdvancedKey),
    gamepad_buttons: [...st.gamepadButtons],
    gamepad_options: toBackupGamepadOptions(st.gamepadOptions),
    macros: st.macros.map((m) => ({ ...m })),
  }));

  return {
    format_version: LIBHMK_BACKUP_FORMAT_VERSION,
    kind: LIBHMK_BACKUP_KIND,
    created_at: options.createdAt ?? new Date().toISOString(),
    firmware_version: active.version,
    active_profile: activeProfile,
    options: toBackupOptions(active.options),
    macros: active.macros.map((m) => ({ ...m })),
    profiles,
    rgb: active.rgb ? toBackupRgbState(active.rgb) : null,
    rgb_layers: active.rgb ? active.rgbLayers.map(toBackupRgbLayer) : [],
    rgb_per_key: active.rgb ? active.rgbPerKey.map((c) => ({ ...c })) : [],
    rgb_indicators: active.indicators ? toBackupRgbIndicators(active.indicators) : null,
    switch_types: active.switchTypes
      ? [...active.switchTypes]
      : options.localPrefs
        ? [...options.localPrefs.switchTypeIds]
        : null,
    perf_config: active.perfConfig ? toBackupPerfConfig(active.perfConfig) : null,
    local_prefs: options.localPrefs ? normalizeLocalPrefs(options.localPrefs) : null,
  };
}

/** Validates a `LibhmkBackup` JSON string or object (matching `LibhmkBackup::validate()` in `src/libhmk.rs`). */
export function parseAndValidateLibhmkBackup(input: string | unknown): LibhmkBackupValidationResult {
  let raw: unknown = input;
  if (typeof input === 'string') {
    try {
      raw = JSON.parse(input);
    } catch (err) {
      return {
        ok: false,
        errors: [`Invalid JSON: ${err instanceof Error ? err.message : String(err)}`],
        warnings: [],
        summary: '',
        backup: null,
      };
    }
  }
  if (!raw || typeof raw !== 'object') {
    return { ok: false, errors: ['Backup must be a JSON object'], warnings: [], summary: '', backup: null };
  }

  const b = raw as Partial<LibhmkBackup>;
  const errors: string[] = [];
  const warnings: string[] = [];

  if (b.format_version !== LIBHMK_BACKUP_FORMAT_VERSION) {
    errors.push(
      `Unsupported backup format_version ${String(b.format_version)} (expected ${LIBHMK_BACKUP_FORMAT_VERSION})`,
    );
  }
  if (b.kind !== LIBHMK_BACKUP_KIND) {
    errors.push(`Unexpected backup kind ${JSON.stringify(b.kind)} (expected "${LIBHMK_BACKUP_KIND}")`);
  }
  if (
    typeof b.active_profile !== 'number' ||
    !Number.isInteger(b.active_profile) ||
    b.active_profile < 0 ||
    b.active_profile >= LIBHMK_LIMITS.NUM_PROFILES
  ) {
    errors.push(`active_profile ${String(b.active_profile)} out of range (0..${LIBHMK_LIMITS.NUM_PROFILES})`);
  }

  if (!Array.isArray(b.macros) || b.macros.length !== LIBHMK_LIMITS.NUM_MACRO_NODES) {
    errors.push(`macros length ${Array.isArray(b.macros) ? b.macros.length : 'missing'} invalid (expected ${LIBHMK_LIMITS.NUM_MACRO_NODES})`);
  } else {
    for (let i = 0; i < b.macros.length; i++) {
      try {
        validateMacroNodeSpBoot(b.macros[i]);
      } catch (err) {
        errors.push(`backup macro node ${i}: ${err instanceof Error ? err.message : String(err)}`);
      }
    }
  }

  if (!Array.isArray(b.profiles) || b.profiles.length !== LIBHMK_LIMITS.NUM_PROFILES) {
    errors.push(`profiles length ${Array.isArray(b.profiles) ? b.profiles.length : 'missing'} invalid (expected ${LIBHMK_LIMITS.NUM_PROFILES})`);
  } else {
    for (let p = 0; p < b.profiles.length; p++) {
      const pn = p + 1;
      const prof = b.profiles[p];
      if (!Array.isArray(prof?.actuation) || prof.actuation.length !== LIBHMK_LIMITS.NUM_KEYS) {
        errors.push(`profile ${pn} actuation length invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
      }
      if (prof?.actuation_hd !== undefined && prof?.actuation_hd !== null) {
        if (
          !Array.isArray(prof.actuation_hd) ||
          prof.actuation_hd.length !== LIBHMK_LIMITS.NUM_KEYS
        ) {
          errors.push(
            `profile ${pn} actuation_hd length invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`,
          );
        }
      }
      if (!Array.isArray(prof?.keymaps) || prof.keymaps.length !== LIBHMK_LIMITS.NUM_LAYERS) {
        errors.push(`profile ${pn} keymaps layer count invalid (expected ${LIBHMK_LIMITS.NUM_LAYERS})`);
      } else {
        for (let l = 0; l < prof.keymaps.length; l++) {
          if (!Array.isArray(prof.keymaps[l]) || prof.keymaps[l].length !== LIBHMK_LIMITS.NUM_KEYS) {
            errors.push(`profile ${pn} keymap layer ${l} length invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
          } else {
            for (let k = 0; k < prof.keymaps[l].length; k++) {
              const kc = prof.keymaps[l][k];
              if (kc === LIBHMK_KC_SP_BOOT && !(l === 1 && k === 27)) {
                errors.push(
                  `profile ${pn} keymap layer ${l} key ${k}: Refused to bind SP_BOOT (0xD4) outside factory Fn1 '\\' slot`,
                );
              }
            }
          }
        }
      }
      if (!Array.isArray(prof?.advanced_keys) || prof.advanced_keys.length !== LIBHMK_LIMITS.NUM_ADVANCED_KEYS) {
        errors.push(`profile ${pn} advanced_keys length invalid (expected ${LIBHMK_LIMITS.NUM_ADVANCED_KEYS})`);
      } else {
        for (let s = 0; s < prof.advanced_keys.length; s++) {
          try {
            validateAdvancedKeySpBoot(fromBackupAdvancedKey(prof.advanced_keys[s]));
          } catch (err) {
            errors.push(`profile ${pn} advanced key slot ${s}: ${err instanceof Error ? err.message : String(err)}`);
          }
        }
      }
      if (!Array.isArray(prof?.gamepad_buttons) || prof.gamepad_buttons.length !== LIBHMK_LIMITS.NUM_KEYS) {
        errors.push(`profile ${pn} gamepad_buttons length invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
      }
      const c = prof?.gamepad_options?.analog_curve;
      if (
        !Array.isArray(c) ||
        c.length !== 4 ||
        !(c[0][0] < c[1][0] && c[1][0] < c[2][0] && c[2][0] < c[3][0])
      ) {
        errors.push(`profile ${pn} gamepad analog_curve X points must be strictly increasing`);
      }
      if (prof?.macros !== undefined && prof?.macros !== null) {
        if (!Array.isArray(prof.macros) || prof.macros.length !== LIBHMK_LIMITS.NUM_MACRO_NODES) {
          errors.push(`profile ${pn} macros length invalid (expected ${LIBHMK_LIMITS.NUM_MACRO_NODES})`);
        } else {
          for (let i = 0; i < prof.macros.length; i++) {
            try {
              validateMacroNodeSpBoot(prof.macros[i]);
            } catch (err) {
              errors.push(`profile ${pn} macro node ${i}: ${err instanceof Error ? err.message : String(err)}`);
            }
          }
        }
      }
    }
  }

  if (b.rgb !== null && b.rgb !== undefined) {
    if (!Array.isArray(b.rgb_layers) || b.rgb_layers.length !== LIBHMK_LIMITS.RGB_MAX_LAYERS) {
      errors.push(`rgb_layers length invalid (expected ${LIBHMK_LIMITS.RGB_MAX_LAYERS})`);
    }
    if (!Array.isArray(b.rgb_per_key) || b.rgb_per_key.length !== LIBHMK_LIMITS.RGB_LED_COUNT) {
      errors.push(`rgb_per_key length invalid (expected ${LIBHMK_LIMITS.RGB_LED_COUNT})`);
    }
  }

  if (b.switch_types !== undefined && b.switch_types !== null) {
    if (!Array.isArray(b.switch_types) || b.switch_types.length !== LIBHMK_LIMITS.NUM_KEYS) {
      errors.push(`switch_types length invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
    }
  }

  if (b.perf_config && Array.isArray(b.perf_config.priority_keys)) {
    const rawMuxCount = countPriorityMuxes(b.perf_config.priority_keys);
    if (rawMuxCount > PERF_MAX_PRIORITY_MUXES) {
      warnings.push(
        `Backup Tachyon 2.0 priority keys span ${rawMuxCount} muxes; restoring will automatically trim to the v2.15 ${PERF_MAX_PRIORITY_MUXES}-mux cap.`,
      );
    }
  }

  if (errors.length > 0) {
    return { ok: false, errors, warnings, summary: '', backup: null };
  }

  const validBackup = b as LibhmkBackup;
  if (!validBackup.local_prefs) {
    warnings.push('Desktop backup has no browser preferences; keeping your current nicknames and switch travel labels.');
  }
  return {
    ok: true,
    errors: [],
    warnings,
    summary: summarizeLibhmkBackup(validBackup),
    backup: validBackup,
  };
}

/** Plain-English single-line summary matching `LibhmkBackup::summary()` in `src/libhmk.rs`. */
export function summarizeLibhmkBackup(backup: LibhmkBackup): string {
  const activeProf = backup.profiles[backup.active_profile];
  const rtActive = activeProf ? activeProf.actuation.filter((a) => a.rt_down > 0).length : 0;
  const rtTotal = backup.profiles.reduce(
    (sum, p) => sum + p.actuation.filter((a) => a.rt_down > 0).length,
    0,
  );
  const advKeys = backup.profiles.reduce(
    (sum, p) => sum + p.advanced_keys.filter((ak) => ak.data !== 'None').length,
    0,
  );
  const hasPerProfileMacros = backup.profiles.some((p) => Array.isArray(p.macros));
  const macroNodes = hasPerProfileMacros
    ? backup.profiles.reduce((sum, p) => sum + countUsedMacroNodes(p.macros ?? []), 0)
    : countUsedMacroNodes(backup.macros);

  const rtStr =
    rtActive === rtTotal
      ? `${rtActive} RT ${rtActive === 1 ? 'key' : 'keys'}`
      : `${rtActive} RT ${rtActive === 1 ? 'key' : 'keys'} (${rtTotal} across profiles)`;
  const advStr = `${advKeys} Advanced ${advKeys === 1 ? 'Key' : 'Keys'}`;
  const macroStr = `${macroNodes} Macro ${macroNodes === 1 ? 'step' : 'steps'}`;

  let rgbDesc = 'Off / Unsupported';
  if (backup.rgb) {
    const base = RGB_BASE_MODES.find((m) => m.id === backup.rgb!.base_mode)?.name ?? 'Custom';
    const activeFx = backup.rgb_layers.filter((l) => l.fx_type !== 0).length;
    const tachyon = backup.rgb.tachyon_mode ? ', Tachyon' : '';
    rgbDesc = activeFx > 0 ? `${base} + ${activeFx} FX${tachyon}` : `${base}${tachyon}`;
  }

  const tourneyTag = backup.perf_config?.tournament_safe ? ' · Tournament Safe' : '';
  return `Profile P${backup.active_profile + 1} active (${backup.profiles.length} profiles) · ${rtStr} · ${advStr} · ${macroStr} · RGB: ${rgbDesc}${tourneyTag}`;
}

/**
 * Converts one profile from `LibhmkBackup` into a `LibhmkStatus` ready to load
 * into the Draft engine (so the user can review every diff in Change Review Modal
 * before applying to hardware).
 */
export function backupProfileToStatus(
  backup: LibhmkBackup,
  profileIndex: number,
  fallbackStatus?: LibhmkStatus,
): LibhmkStatus {
  const p = Math.max(0, Math.min(backup.profiles.length - 1, profileIndex));
  const prof = backup.profiles[p];
  const version = fallbackStatus?.version ?? backup.firmware_version;
  const rgb = backup.rgb ? fromBackupRgbState(backup.rgb) : null;
  const indicators = backup.rgb_indicators ? fromBackupRgbIndicators(backup.rgb_indicators) : null;
  const keyCal = fallbackStatus?.keyCal ? fallbackStatus.keyCal.map((c) => ({ ...c })) : null;
  const switchTypes = fallbackStatus?.switchTypes ? [...fallbackStatus.switchTypes] : null;
  const health = fallbackStatus?.health ? { ...fallbackStatus.health } : null;
  const measuredScanHz = fallbackStatus?.measuredScanHz ?? null;
  const targetSupportsTournament = !fallbackStatus || supportsTournamentSafe(fallbackStatus);
  const perfConfig =
    fallbackStatus?.perfConfig === null
      ? null
      : backup.perf_config
        ? (() => {
            const parsed = fromBackupPerfConfig(backup.perf_config);
            return {
              ...parsed,
              tournamentSafe: targetSupportsTournament ? Boolean(parsed.tournamentSafe) : false,
            };
          })()
        : fallbackStatus?.perfConfig
          ? {
              antiTouch: fallbackStatus.perfConfig.antiTouch,
              hyperTachyon: fallbackStatus.perfConfig.hyperTachyon,
              tournamentSafe: targetSupportsTournament
                ? Boolean(fallbackStatus.perfConfig.tournamentSafe)
                : false,
              priorityKeys: [...fallbackStatus.perfConfig.priorityKeys],
            }
          : null;
  const legacyActuation = prof.actuation.map(fromBackupActuation);
  let actuationHd: LibhmkActuationHd[] | null | undefined = undefined;
  if (fallbackStatus?.actuationHd === null) {
    actuationHd = null;
  } else if (
    Array.isArray(prof.actuation_hd) &&
    prof.actuation_hd.length === LIBHMK_LIMITS.NUM_KEYS
  ) {
    actuationHd = prof.actuation_hd.map(fromBackupActuationHd);
  } else if (supportsActuationHd(fallbackStatus)) {
    actuationHd = legacyActuation.map((leg) => actuationHdFromLegacy(leg, 3.5));
  }
  const detected = detectCustomReleaseVersion({
    version,
    rgb,
    keyCal,
    indicators,
    switchTypes,
    health,
    perfConfig,
    actuationHd,
  });
  return {
    version,
    versionString: fallbackStatus?.versionString ?? detected.releaseVersion,
    protocolVersion: fallbackStatus?.protocolVersion ?? detected.protocolVersion,
    profile: p,
    metadata: getLibhmkMetadata(),
    options: fromBackupOptions(backup.options),
    keymaps: prof.keymaps.map((l) => [...l]),
    actuation: legacyActuation,
    ...(actuationHd !== undefined ? { actuationHd } : {}),
    advancedKeys: prof.advanced_keys.map(fromBackupAdvancedKey),
    macros: (prof.macros ?? backup.macros).map((m) => ({ ...m })),
    gamepadButtons: [...prof.gamepad_buttons],
    gamepadOptions: fromBackupGamepadOptions(prof.gamepad_options),
    rgb,
    rgbLayers: backup.rgb ? backup.rgb_layers.map(fromBackupRgbLayer) : [],
    rgbPerKey: backup.rgb ? backup.rgb_per_key.map((c) => ({ ...c })) : [],
    indicators,
    keyCal,
    switchTypes,
    health,
    measuredScanHz,
    perfConfig,
  };
}

// ---------------------------------------------------------------------------
// Hardware 4-Profile Read & Restore (mirrors `LibhmkDevice::read/restore_full_backup`)
// ---------------------------------------------------------------------------

/**
 * Reads all 4 onboard profiles directly by index (`0..3`) without calling `setProfile`,
 * plus global options and RGB bundle, returning a desktop-compatible `LibhmkBackup`.
 */
export async function readFullBackup(
  client: LibhmkClient,
  options: { localPrefs?: StudioLocalPrefs | null; onProgress?: (msg: string) => void } = {},
): Promise<LibhmkBackup> {
  return await client.withExclusiveLock(async () => {
    options.onProgress?.('Reading firmware version & global options…');
    const firmwareVersion = await client.getFirmwareVersion();
    const activeProfile = await client.getProfile();
    const usbOpts = await client.getOptions();

    options.onProgress?.('Reading RGB lighting & LeiifaMLv2 indicators…');
    const rgb = await client.getRgbState();
    const rgbLayers: LibhmkRgbLayer[] = [];
    let rgbPerKey: RgbColor[] = [];
    let indicators: LibhmkRgbIndicators | null = null;
    if (rgb) {
      for (let i = 0; i < LIBHMK_LIMITS.RGB_MAX_LAYERS; i++) {
        rgbLayers.push(await client.getRgbLayer(i));
      }
      rgbPerKey = await client.getRgbPerKey();
      indicators = await client.getRgbIndicators();
    }
    const switchTypes = await client.getSwitchTypes();
    const perfConfig = await client.getPerfConfig();

    const profilesStatus: LibhmkStatus[] = [];
    for (let p = 0; p < LIBHMK_LIMITS.NUM_PROFILES; p++) {
      options.onProgress?.(`Reading onboard Profile P${p + 1} of 4…`);
      const keymaps: number[][] = [];
      for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
        keymaps.push(await client.getKeymap(p, l));
      }
      const actuation = await client.getActuationMap(p);
      const actuationHd = await client.getActuationHdMap(p);
      const advancedKeys = await client.getAdvancedKeys(p);
      const macros = await client.getMacros(p);
      const gamepadButtons = await client.getGamepadButtons(p);
      const gamepadOptions = await client.getGamepadOptions(p);

      const detected = detectCustomReleaseVersion({
        version: firmwareVersion,
        rgb,
        keyCal: null,
        indicators,
        switchTypes,
        perfConfig,
        actuationHd,
      });
      profilesStatus.push({
        version: firmwareVersion,
        versionString: detected.releaseVersion,
        protocolVersion: detected.protocolVersion,
        profile: p,
        metadata: getLibhmkMetadata(),
        options: { ...usbOpts },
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
        keyCal: null,
        switchTypes: switchTypes ? [...switchTypes] : null,
        perfConfig: perfConfig
          ? {
              antiTouch: perfConfig.antiTouch,
              hyperTachyon: perfConfig.hyperTachyon,
              tournamentSafe: Boolean(perfConfig.tournamentSafe),
              priorityKeys: [...perfConfig.priorityKeys],
            }
          : null,
      });
    }

    return buildLibhmkBackupFromProfiles(profilesStatus, activeProfile, {
      localPrefs: options.localPrefs,
    });
  });
}

/**
 * Validates and restores all 4 onboard profiles + global options + RGB from a
 * `LibhmkBackup` to hardware under `withExclusiveLock`, diff-writing ONLY changed
 * ranges and refusing any newly injected `SP_BOOT (0xD4)` BEFORE writing a single byte.
 */
export async function restoreFullBackup(
  client: LibhmkClient,
  backupInput: LibhmkBackup | string,
  onProgress?: (progress: { step: number; total: number; message: string; op?: ApplyDiffProgress['op'] }) => void,
): Promise<LibhmkStatus> {
  const validated = parseAndValidateLibhmkBackup(backupInput);
  if (!validated.ok || !validated.backup) {
    throw new Error(`Invalid backup: ${validated.errors.join('; ')}`);
  }
  const backup = validated.backup;

  return await client.withExclusiveLock(async () => {
    onProgress?.({ step: 1, total: 6, message: 'Reading current keyboard state for safety validation…' });
    const curBackup = await (async () => {
      const firmwareVersion = await client.getFirmwareVersion();
      const activeProfile = await client.getProfile();
      const usbOpts = await client.getOptions();
      const rgb = await client.getRgbState();
      const rgbLayers: LibhmkRgbLayer[] = [];
      let rgbPerKey: RgbColor[] = [];
      let indicators: LibhmkRgbIndicators | null = null;
      if (rgb) {
        for (let i = 0; i < LIBHMK_LIMITS.RGB_MAX_LAYERS; i++) {
          rgbLayers.push(await client.getRgbLayer(i));
        }
        rgbPerKey = await client.getRgbPerKey();
        indicators = await client.getRgbIndicators();
      }
      const switchTypes = await client.getSwitchTypes();
      const health = await client.getHealth();
      const perfConfig = await client.getPerfConfig();
      const profiles: LibhmkStatus[] = [];
      for (let p = 0; p < LIBHMK_LIMITS.NUM_PROFILES; p++) {
        const keymaps: number[][] = [];
        for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
          keymaps.push(await client.getKeymap(p, l));
        }
        const actuation = await client.getActuationMap(p);
        const actuationHd = await client.getActuationHdMap(p);
        const detected = detectCustomReleaseVersion({
          version: firmwareVersion,
          rgb,
          keyCal: null,
          indicators,
          switchTypes,
          health,
          perfConfig,
          actuationHd,
        });
        profiles.push({
          version: firmwareVersion,
          versionString: detected.releaseVersion,
          protocolVersion: detected.protocolVersion,
          profile: p,
          metadata: getLibhmkMetadata(),
          options: { ...usbOpts },
          keymaps,
          actuation,
          actuationHd,
          advancedKeys: await client.getAdvancedKeys(p),
          macros: await client.getMacros(p),
          gamepadButtons: await client.getGamepadButtons(p),
          gamepadOptions: await client.getGamepadOptions(p),
          rgb,
          rgbLayers,
          rgbPerKey,
          indicators,
          keyCal: null,
          switchTypes: switchTypes ? [...switchTypes] : null,
          health: health ? { ...health } : null,
          measuredScanHz: null,
          perfConfig: perfConfig
            ? {
                antiTouch: perfConfig.antiTouch,
                hyperTachyon: perfConfig.hyperTachyon,
                tournamentSafe: Boolean(perfConfig.tournamentSafe),
                priorityKeys: [...perfConfig.priorityKeys],
              }
            : null,
        });
      }
      return {
        activeProfile,
        profiles,
        hasRgb: rgb !== null,
        hasIndicators: indicators !== null,
        curSwitchTypes: switchTypes,
        curPerfConfig: perfConfig,
      };
    })();

    // Validate SP_BOOT preservation across ALL 4 profiles x 4 layers BEFORE writing a single byte!
    for (let p = 0; p < LIBHMK_LIMITS.NUM_PROFILES; p++) {
      for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
        validateKeymapSpBoot(curBackup.profiles[p].keymaps[l], backup.profiles[p].keymaps[l]);
      }
    }

    // Apply each profile's minimal diff
    for (let p = 0; p < LIBHMK_LIMITS.NUM_PROFILES; p++) {
      onProgress?.({ step: 2 + p, total: 6, message: `Restoring Profile P${p + 1} of 4…` });
      const curSt = curBackup.profiles[p];
      const dstSt = backupProfileToStatus(backup, p, curSt);
      // Only restore RGB / indicators on final pass if hardware supports them
      dstSt.rgb = p === LIBHMK_LIMITS.NUM_PROFILES - 1 && curBackup.hasRgb ? dstSt.rgb : curSt.rgb;
      dstSt.rgbLayers =
        p === LIBHMK_LIMITS.NUM_PROFILES - 1 && curBackup.hasRgb ? dstSt.rgbLayers : curSt.rgbLayers;
      dstSt.rgbPerKey =
        p === LIBHMK_LIMITS.NUM_PROFILES - 1 && curBackup.hasRgb ? dstSt.rgbPerKey : curSt.rgbPerKey;
      dstSt.indicators =
        p === LIBHMK_LIMITS.NUM_PROFILES - 1 && curBackup.hasIndicators
          ? dstSt.indicators
          : curSt.indicators;
      // Only write global options & perf config once (on profile 0)
      if (p > 0) {
        dstSt.options = { ...curSt.options };
        dstSt.perfConfig = curSt.perfConfig
          ? {
              antiTouch: curSt.perfConfig.antiTouch,
              hyperTachyon: curSt.perfConfig.hyperTachyon,
              tournamentSafe: Boolean(curSt.perfConfig.tournamentSafe),
              priorityKeys: [...curSt.perfConfig.priorityKeys],
            }
          : curSt.perfConfig;
      }

      const diff = computeDraftDiff(curSt, dstSt);
      for (const op of diff.ops) {
        switch (op.kind) {
          case 'set_options':
            await client.setOptions(op.options);
            break;
          case 'set_perf_config':
            await client.setPerfConfig(op.perfConfig);
            break;
          case 'set_actuation_range':
            await client.setActuationRange(op.profile, op.offset, op.slice);
            break;
          case 'set_actuation_hd_range':
            await client.setActuationHdRange(op.profile, op.offset, op.slice);
            break;
          case 'set_keymap_range':
            await client.setKeymapRange(op.profile, op.layer, op.offset, op.slice);
            break;
          case 'set_advanced_keys_range':
            await client.setAdvancedKeysRange(op.profile, op.startSlot, op.slots);
            break;
          case 'set_macros_range':
            await client.setMacrosRange(op.profile, op.startNode, op.nodes);
            break;
          case 'set_gamepad_buttons_range':
            await client.setGamepadButtonsRange(op.profile, op.offset, op.slice);
            break;
          case 'set_gamepad_options':
            await client.setGamepadOptions(op.profile, op.options);
            break;
          case 'set_rgb_per_key_range':
            await client.setRgbPerKeyRange(op.offset, op.colors);
            break;
          case 'set_rgb_layer':
            await client.setRgbLayer(op.index, op.layer);
            break;
          case 'set_rgb_state':
            await client.setRgbState(op.state);
            break;
          case 'set_rgb_indicators':
            await client.setRgbIndicators(op.indicators);
            break;
        }
      }
    }

    if (curBackup.activeProfile !== backup.active_profile) {
      await client.setProfile(backup.active_profile);
    }

    let restoredSwitchTypes = curBackup.curSwitchTypes;
    if (
      curBackup.curSwitchTypes !== null &&
      Array.isArray(backup.switch_types) &&
      backup.switch_types.length === LIBHMK_LIMITS.NUM_KEYS
    ) {
      const targetSw = backup.switch_types.map(sanitizeSwitchType);
      const changed = targetSw.some((v, i) => v !== curBackup.curSwitchTypes![i]);
      if (changed) {
        await client.setSwitchTypes(targetSw);
      }
      restoredSwitchTypes = targetSw;
    }

    onProgress?.({ step: 6, total: 6, message: 'Backup restored cleanly.' });
    const finalStatus = backupProfileToStatus(backup, backup.active_profile, {
      ...curBackup.profiles[backup.active_profile],
      switchTypes: restoredSwitchTypes ? [...restoredSwitchTypes] : null,
    });
    return cloneLibhmkStatus(finalStatus);
  });
}

// Re-export changedRanges helper for callers inspecting backup diffs
export { changedRanges };
