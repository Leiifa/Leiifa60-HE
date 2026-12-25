/**
 * Draft-First State, Undo/Redo/Revert History, Plain-English Diff Summary,
 * Minimal Batched Ranged Write Engine, Macro Linked-List Pool, and Fn Layer Helpers.
 *
 * Nothing is written to hardware until `applyDiff()` runs under `withExclusiveLock`.
 */

import { LIBHMK_LIMITS } from './constants';
import {
  displayMmFor,
  estimateHyperTachyonRates,
  RGB_BASE_MODES,
  RGB_FX_TYPES,
  type LibhmkActuation,
  type LibhmkActuationHd,
  type LibhmkAdvancedKey,
  type LibhmkGamepadOptions,
  type LibhmkMacroNode,
  type LibhmkOptions,
  type LibhmkPerfConfig,
  type LibhmkRgbGlobalState,
  type LibhmkRgbIndicators,
  type LibhmkRgbLayer,
  type LibhmkStatus,
  type RgbColor,
} from './libhmk';
import {
  actuationHdFromLegacy,
  actuationHdToLegacy,
  changedRanges,
  computeRgbIndicatorsFlags,
  countPriorityMuxes,
  fiveUmToMm,
  libhmkKeycodeName,
  sanitizePriorityKeys,
  validateKeymapSpBoot,
  type LibhmkWriteTarget,
} from './libhmkWrite';

export type StudioDirtyTab =
  | 'quick'
  | 'actuation'
  | 'switches'
  | 'lighting'
  | 'remap'
  | 'advanced'
  | 'gamepad'
  | 'settings';

export type DraftChangeArea =
  | 'options'
  | 'perf'
  | 'actuation'
  | 'keymap'
  | 'advanced'
  | 'macros'
  | 'gamepad'
  | 'lighting'
  | 'indicators';

export interface DraftChangeItem {
  readonly id: string;
  readonly area: DraftChangeArea;
  readonly tab: StudioDirtyTab;
  readonly text: string;
  readonly keys: number[];
}

export type DraftWriteOp =
  | { readonly kind: 'set_options'; readonly options: LibhmkOptions }
  | { readonly kind: 'set_perf_config'; readonly perfConfig: LibhmkPerfConfig }
  | { readonly kind: 'set_actuation_range'; readonly profile: number; readonly offset: number; readonly slice: LibhmkActuation[] }
  | { readonly kind: 'set_actuation_hd_range'; readonly profile: number; readonly offset: number; readonly slice: LibhmkActuationHd[] }
  | { readonly kind: 'set_keymap_range'; readonly profile: number; readonly layer: number; readonly offset: number; readonly slice: number[] }
  | { readonly kind: 'set_advanced_keys_range'; readonly profile: number; readonly startSlot: number; readonly slots: LibhmkAdvancedKey[] }
  | { readonly kind: 'set_macros_range'; readonly profile: number; readonly startNode: number; readonly nodes: LibhmkMacroNode[] }
  | { readonly kind: 'set_gamepad_buttons_range'; readonly profile: number; readonly offset: number; readonly slice: number[] }
  | { readonly kind: 'set_gamepad_options'; readonly profile: number; readonly options: LibhmkGamepadOptions }
  | { readonly kind: 'set_rgb_per_key_range'; readonly offset: number; readonly colors: RgbColor[] }
  | { readonly kind: 'set_rgb_layer'; readonly index: number; readonly layer: LibhmkRgbLayer }
  | { readonly kind: 'set_rgb_state'; readonly state: LibhmkRgbGlobalState }
  | { readonly kind: 'set_rgb_indicators'; readonly indicators: LibhmkRgbIndicators };

export interface DraftDiffResult {
  readonly isDirty: boolean;
  readonly changeCount: number;
  readonly dirtyKeys: Set<number>;
  readonly dirtyTabs: Set<StudioDirtyTab>;
  readonly dirtyLayers: [boolean, boolean, boolean, boolean];
  readonly changes: DraftChangeItem[];
  readonly ops: DraftWriteOp[];
}

export interface DraftHistoryEntry {
  readonly status: LibhmkStatus;
  readonly label: string;
  readonly timestamp: number;
}

export interface DraftState {
  readonly live: LibhmkStatus;
  readonly draft: LibhmkStatus;
  readonly past: readonly DraftHistoryEntry[];
  readonly future: readonly DraftHistoryEntry[];
  readonly maxHistory: number;
}

export interface ApplyDiffProgress {
  readonly current: number;
  readonly total: number;
  readonly op: DraftWriteOp;
  readonly message: string;
}

export interface ApplyDiffResult {
  readonly appliedOps: number;
  readonly writtenAreas: DraftChangeArea[];
  readonly updatedLive: LibhmkStatus;
}

const KEY_SHORT_NAMES: readonly string[] = [
  'Esc', '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '-', '=', 'Bksp',
  'Tab', 'Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P', '[', ']', '\\',
  'Caps', 'A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L', ';', "'", 'Enter',
  'L-Shift', 'Z', 'X', 'C', 'V', 'B', 'N', 'M', ',', '.', '/', 'R-Shift',
  'L-Ctrl', 'L-Win', 'L-Alt', 'Space', 'R-Alt', 'Menu', 'R-Ctrl', 'Fn',
];

function keyLabel(idx: number): string {
  return KEY_SHORT_NAMES[idx] ?? `Key ${idx}`;
}

function formatKeyList(keys: readonly number[]): string {
  const MAX = 6;
  const shown = keys.slice(0, MAX).map(keyLabel);
  if (keys.length > MAX) {
    shown.push(`+${keys.length - MAX} more`);
  }
  return shown.join(', ');
}

function rgbHex(c: RgbColor): string {
  const h = (n: number) => (n & 0xff).toString(16).padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`;
}

// ---------------------------------------------------------------------------
// Deep cloning & structural equality helpers
// ---------------------------------------------------------------------------

function cloneRgb(c: RgbColor): RgbColor {
  return { r: c.r, g: c.g, b: c.b };
}

export function cloneAdvancedKey(ak: LibhmkAdvancedKey): LibhmkAdvancedKey {
  switch (ak.data.kind) {
    case 'none':
      return { layer: ak.layer, key: ak.key, data: { kind: 'none' } };
    case 'null_bind':
      return { layer: ak.layer, key: ak.key, data: { ...ak.data } };
    case 'dks':
      return {
        layer: ak.layer,
        key: ak.key,
        data: {
          kind: 'dks',
          keycodes: [...ak.data.keycodes] as [number, number, number, number],
          bitmap: [...ak.data.bitmap] as [number, number, number, number],
          bottomOutPoint: ak.data.bottomOutPoint,
        },
      };
    case 'tap_hold':
      return { layer: ak.layer, key: ak.key, data: { ...ak.data } };
    case 'toggle':
      return { layer: ak.layer, key: ak.key, data: { ...ak.data } };
    case 'macro':
      return { layer: ak.layer, key: ak.key, data: { ...ak.data } };
  }
}

export function cloneLibhmkStatus(st: LibhmkStatus): LibhmkStatus {
  return {
    version: st.version,
    versionString: st.versionString,
    protocolVersion: st.protocolVersion,
    profile: st.profile,
    metadata: { ...st.metadata },
    options: { ...st.options },
    keymaps: st.keymaps.map((layer) => [...layer]),
    actuation: st.actuation.map((a) => ({ ...a })),
    ...(st.actuationHd !== undefined
      ? { actuationHd: st.actuationHd ? st.actuationHd.map((a) => ({ ...a })) : null }
      : {}),
    advancedKeys: st.advancedKeys.map(cloneAdvancedKey),
    macros: st.macros.map((m) => ({ ...m })),
    gamepadButtons: [...st.gamepadButtons],
    gamepadOptions: {
      analogCurve: st.gamepadOptions.analogCurve.map(([x, y]) => [x, y]) as LibhmkGamepadOptions['analogCurve'],
      keyboardEnabled: st.gamepadOptions.keyboardEnabled,
      gamepadOverride: st.gamepadOptions.gamepadOverride,
      squareJoystick: st.gamepadOptions.squareJoystick,
      snappyJoystick: st.gamepadOptions.snappyJoystick,
    },
    rgb: st.rgb
      ? {
          ...st.rgb,
          baseColorA: cloneRgb(st.rgb.baseColorA),
          baseColorB: cloneRgb(st.rgb.baseColorB),
        }
      : null,
    rgbLayers: st.rgbLayers.map((l) => ({
      ...l,
      colorA: cloneRgb(l.colorA),
      colorB: cloneRgb(l.colorB),
    })),
    rgbPerKey: st.rgbPerKey.map(cloneRgb),
    indicators: st.indicators
      ? {
          ...st.indicators,
          capsColor: cloneRgb(st.indicators.capsColor),
          fnLayerColors: [
            cloneRgb(st.indicators.fnLayerColors[0]),
            cloneRgb(st.indicators.fnLayerColors[1]),
            cloneRgb(st.indicators.fnLayerColors[2]),
          ],
          groupNavColor: cloneRgb(st.indicators.groupNavColor),
          groupFkeyColor: cloneRgb(st.indicators.groupFkeyColor),
          groupMediaColor: cloneRgb(st.indicators.groupMediaColor),
          groupSysColor: cloneRgb(st.indicators.groupSysColor),
        }
      : null,
    keyCal: st.keyCal ? st.keyCal.map((c) => ({ ...c })) : null,
    switchTypes: st.switchTypes ? [...st.switchTypes] : null,
    health: st.health
      ? {
          ...st.health,
          ...(st.health.ext !== undefined
            ? { ext: st.health.ext ? { ...st.health.ext } : null }
            : {}),
        }
      : null,
    measuredScanHz: st.measuredScanHz ?? null,
    perfConfig: st.perfConfig
      ? {
          antiTouch: st.perfConfig.antiTouch,
          hyperTachyon: st.perfConfig.hyperTachyon,
          tournamentSafe: Boolean(st.perfConfig.tournamentSafe),
          priorityKeys: sanitizePriorityKeys(st.perfConfig.priorityKeys, false),
        }
      : st.perfConfig === null
        ? null
        : undefined,
  };
}

function rgbEq(a: RgbColor, b: RgbColor): boolean {
  return a.r === b.r && a.g === b.g && a.b === b.b;
}

function optionsEq(a: LibhmkOptions, b: LibhmkOptions): boolean {
  return (
    a.xinputEnabled === b.xinputEnabled &&
    a.highPollingRateEnabled === b.highPollingRateEnabled &&
    a.rawExtra === b.rawExtra
  );
}

function actuationEq(a: LibhmkActuation, b: LibhmkActuation): boolean {
  return (
    a.actuationPoint === b.actuationPoint &&
    a.rtDown === b.rtDown &&
    a.rtUp === b.rtUp &&
    a.continuous === b.continuous
  );
}

function actuationHdEq(a: LibhmkActuationHd, b: LibhmkActuationHd): boolean {
  return (
    a.act5um === b.act5um &&
    a.rtDown5um === b.rtDown5um &&
    a.rtUp5um === b.rtUp5um &&
    a.continuous === b.continuous
  );
}

function advancedKeyEq(a: LibhmkAdvancedKey, b: LibhmkAdvancedKey): boolean {
  if (a.data.kind === 'none' && b.data.kind === 'none') {
    return true;
  }
  if (a.layer !== b.layer || a.key !== b.key || a.data.kind !== b.data.kind) {
    return false;
  }
  switch (a.data.kind) {
    case 'none':
      return true;
    case 'null_bind': {
      const bd = b.data as Extract<LibhmkAdvancedKey['data'], { kind: 'null_bind' }>;
      return (
        a.data.secondaryKey === bd.secondaryKey &&
        a.data.behavior === bd.behavior &&
        a.data.bottomOutPoint === bd.bottomOutPoint
      );
    }
    case 'dks': {
      const bd = b.data as Extract<LibhmkAdvancedKey['data'], { kind: 'dks' }>;
      return (
        a.data.bottomOutPoint === bd.bottomOutPoint &&
        a.data.keycodes.every((v, i) => v === bd.keycodes[i]) &&
        a.data.bitmap.every((v, i) => v === bd.bitmap[i])
      );
    }
    case 'tap_hold': {
      const bd = b.data as Extract<LibhmkAdvancedKey['data'], { kind: 'tap_hold' }>;
      return (
        a.data.tapKeycode === bd.tapKeycode &&
        a.data.holdKeycode === bd.holdKeycode &&
        a.data.tappingTerm === bd.tappingTerm &&
        a.data.holdOnOtherKeyPress === bd.holdOnOtherKeyPress
      );
    }
    case 'toggle': {
      const bd = b.data as Extract<LibhmkAdvancedKey['data'], { kind: 'toggle' }>;
      return a.data.keycode === bd.keycode && a.data.tappingTerm === bd.tappingTerm;
    }
    case 'macro': {
      const bd = b.data as Extract<LibhmkAdvancedKey['data'], { kind: 'macro' }>;
      return a.data.head === bd.head;
    }
  }
}

function macroNodeEq(a: LibhmkMacroNode, b: LibhmkMacroNode): boolean {
  return (
    a.keycode === b.keycode &&
    a.action === b.action &&
    a.delay === b.delay &&
    a.next === b.next
  );
}

function gamepadOptionsEq(a: LibhmkGamepadOptions, b: LibhmkGamepadOptions): boolean {
  return (
    a.keyboardEnabled === b.keyboardEnabled &&
    a.gamepadOverride === b.gamepadOverride &&
    a.squareJoystick === b.squareJoystick &&
    a.snappyJoystick === b.snappyJoystick &&
    a.analogCurve.every(
      ([x, y], i) => x === b.analogCurve[i][0] && y === b.analogCurve[i][1],
    )
  );
}

function rgbStateEq(a: LibhmkRgbGlobalState | null, b: LibhmkRgbGlobalState | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.brightness === b.brightness &&
    a.brightnessUnlock === b.brightnessUnlock &&
    a.tachyonMode === b.tachyonMode &&
    a.presetId === b.presetId &&
    a.baseMode === b.baseMode &&
    a.baseDir === b.baseDir &&
    rgbEq(a.baseColorA, b.baseColorA) &&
    rgbEq(a.baseColorB, b.baseColorB)
  );
}

function rgbLayerEq(a: LibhmkRgbLayer, b: LibhmkRgbLayer): boolean {
  return (
    a.fxType === b.fxType &&
    a.blend === b.blend &&
    a.dir === b.dir &&
    a.speed === b.speed &&
    a.width === b.width &&
    a.opacity === b.opacity &&
    rgbEq(a.colorA, b.colorA) &&
    rgbEq(a.colorB, b.colorB)
  );
}

function rgbIndicatorsEq(a: LibhmkRgbIndicators | null, b: LibhmkRgbIndicators | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    computeRgbIndicatorsFlags(a) === computeRgbIndicatorsFlags(b) &&
    rgbEq(a.capsColor, b.capsColor) &&
    rgbEq(a.fnLayerColors[0], b.fnLayerColors[0]) &&
    rgbEq(a.fnLayerColors[1], b.fnLayerColors[1]) &&
    rgbEq(a.fnLayerColors[2], b.fnLayerColors[2]) &&
    rgbEq(a.groupNavColor, b.groupNavColor) &&
    rgbEq(a.groupFkeyColor, b.groupFkeyColor) &&
    rgbEq(a.groupMediaColor, b.groupMediaColor) &&
    rgbEq(a.groupSysColor, b.groupSysColor)
  );
}

function perfConfigEq(a: LibhmkPerfConfig | null | undefined, b: LibhmkPerfConfig | null | undefined): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  if (
    a.antiTouch !== b.antiTouch ||
    a.hyperTachyon !== b.hyperTachyon ||
    Boolean(a.tournamentSafe) !== Boolean(b.tournamentSafe)
  ) {
    return false;
  }
  const ak = sanitizePriorityKeys(a.priorityKeys, false);
  const bk = sanitizePriorityKeys(b.priorityKeys, false);
  if (ak.length !== bk.length) return false;
  return ak.every((v, i) => v === bk[i]);
}

export function statusSettingsEq(a: LibhmkStatus, b: LibhmkStatus): boolean {
  if (!optionsEq(a.options, b.options)) return false;
  if (!perfConfigEq(a.perfConfig, b.perfConfig)) return false;
  for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
    for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
      if (a.keymaps[l][k] !== b.keymaps[l][k]) return false;
    }
  }
  const bothHd =
    Array.isArray(a.actuationHd) &&
    a.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS &&
    Array.isArray(b.actuationHd) &&
    b.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS;
  for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
    if (bothHd) {
      if (!actuationHdEq(a.actuationHd![k], b.actuationHd![k])) return false;
    } else if (!actuationEq(a.actuation[k], b.actuation[k])) {
      return false;
    }
    if (a.gamepadButtons[k] !== b.gamepadButtons[k]) return false;
  }
  for (let s = 0; s < LIBHMK_LIMITS.NUM_ADVANCED_KEYS; s++) {
    if (!advancedKeyEq(a.advancedKeys[s], b.advancedKeys[s])) return false;
  }
  for (let m = 0; m < LIBHMK_LIMITS.NUM_MACRO_NODES; m++) {
    if (!macroNodeEq(a.macros[m], b.macros[m])) return false;
  }
  if (!gamepadOptionsEq(a.gamepadOptions, b.gamepadOptions)) return false;
  if (!rgbStateEq(a.rgb, b.rgb)) return false;
  if (a.rgbLayers.length !== b.rgbLayers.length) return false;
  for (let i = 0; i < a.rgbLayers.length; i++) {
    if (!rgbLayerEq(a.rgbLayers[i], b.rgbLayers[i])) return false;
  }
  if (a.rgbPerKey.length !== b.rgbPerKey.length) return false;
  for (let i = 0; i < a.rgbPerKey.length; i++) {
    if (!rgbEq(a.rgbPerKey[i], b.rgbPerKey[i])) return false;
  }
  if (!rgbIndicatorsEq(a.indicators, b.indicators)) return false;
  return true;
}

// ---------------------------------------------------------------------------
// Immutable Draft History Engine
// ---------------------------------------------------------------------------

export function createDraft(live: LibhmkStatus, maxHistory = 64): DraftState {
  const cleanLive = cloneLibhmkStatus(live);
  return {
    live: cleanLive,
    draft: cloneLibhmkStatus(cleanLive),
    past: [],
    future: [],
    maxHistory: Math.max(1, maxHistory),
  };
}

export function updateDraft(
  state: DraftState,
  mutator: (draft: LibhmkStatus) => void,
  label = 'Edit',
  options: { mergeIntoLast?: boolean } = {},
): DraftState {
  const nextDraft = cloneLibhmkStatus(state.draft);
  mutator(nextDraft);
  // Keep indicators.flags synchronized with boolean helpers if UI mutated booleans directly
  if (nextDraft.indicators) {
    nextDraft.indicators.flags = computeRgbIndicatorsFlags(nextDraft.indicators);
  }
  // If a caller mutated legacy `actuation[k]` without touching `actuationHd[k]`, mirror it cleanly
  if (
    Array.isArray(nextDraft.actuationHd) &&
    nextDraft.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS &&
    Array.isArray(state.draft.actuationHd) &&
    state.draft.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS
  ) {
    for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
      if (
        actuationHdEq(state.draft.actuationHd[k], nextDraft.actuationHd[k]) &&
        !actuationEq(state.draft.actuation[k], nextDraft.actuation[k])
      ) {
        nextDraft.actuationHd[k] = actuationHdFromLegacy(nextDraft.actuation[k], 3.5);
      }
    }
  }
  if (statusSettingsEq(state.draft, nextDraft)) {
    return state;
  }

  let nextPast: DraftHistoryEntry[];
  if (options.mergeIntoLast && state.past.length > 0) {
    // Coalesce continuous slider drags onto the single existing undo snapshot
    nextPast = [...state.past];
  } else {
    nextPast = [
      ...state.past,
      { status: cloneLibhmkStatus(state.draft), label, timestamp: Date.now() },
    ];
    if (nextPast.length > state.maxHistory) {
      nextPast = nextPast.slice(nextPast.length - state.maxHistory);
    }
  }

  return {
    ...state,
    draft: nextDraft,
    past: nextPast,
    future: [],
  };
}

export function canUndoDraft(state: DraftState): boolean {
  return state.past.length > 0;
}

export function canRedoDraft(state: DraftState): boolean {
  return state.future.length > 0;
}

export function undoDraft(state: DraftState): DraftState {
  if (state.past.length === 0) return state;
  const previous = state.past[state.past.length - 1];
  const nextPast = state.past.slice(0, -1);
  const nextFuture: DraftHistoryEntry[] = [
    { status: cloneLibhmkStatus(state.draft), label: previous.label, timestamp: Date.now() },
    ...state.future,
  ];
  return {
    ...state,
    draft: cloneLibhmkStatus(previous.status),
    past: nextPast,
    future: nextFuture,
  };
}

export function redoDraft(state: DraftState): DraftState {
  if (state.future.length === 0) return state;
  const next = state.future[0];
  const nextFuture = state.future.slice(1);
  const nextPast: DraftHistoryEntry[] = [
    ...state.past,
    { status: cloneLibhmkStatus(state.draft), label: next.label, timestamp: Date.now() },
  ];
  return {
    ...state,
    draft: cloneLibhmkStatus(next.status),
    past: nextPast,
    future: nextFuture,
  };
}

/** Reverts `draft` back to `live` (pushed onto undo stack so Revert itself can be undone). */
export function revertDraft(state: DraftState): DraftState {
  if (statusSettingsEq(state.live, state.draft)) {
    return state;
  }
  return updateDraft(
    state,
    (draft) => {
      const clean = cloneLibhmkStatus(state.live);
      Object.assign(draft, clean);
    },
    'Revert all changes',
  );
}

/** Marks `newLive` as persisted on hardware and clears dirty state (resetting history). */
export function commitDraft(state: DraftState, newLive: LibhmkStatus): DraftState {
  return createDraft(newLive, state.maxHistory);
}

// ---------------------------------------------------------------------------
// Diff Computation & Minimal Batched Ranged Ops
// ---------------------------------------------------------------------------

function describeAdvancedKey(ak: LibhmkAdvancedKey): string {
  switch (ak.data.kind) {
    case 'none':
      return 'Empty';
    case 'null_bind':
      return ak.data.behavior === 4
        ? `Rappy Snappy (${keyLabel(ak.key)} + ${keyLabel(ak.data.secondaryKey)})`
        : `SOCD (${keyLabel(ak.key)} + ${keyLabel(ak.data.secondaryKey)})`;
    case 'dks':
      return `DKS (${keyLabel(ak.key)})`;
    case 'tap_hold':
      return `Mod-Tap (${keyLabel(ak.key)}: tap ${libhmkKeycodeName(ak.data.tapKeycode)} / hold ${libhmkKeycodeName(ak.data.holdKeycode)}, ${ak.data.tappingTerm} ms)`;
    case 'toggle':
      return `Toggle (${keyLabel(ak.key)}: ${libhmkKeycodeName(ak.data.keycode)})`;
    case 'macro':
      return `Macro (head #${ak.data.head})`;
  }
}

export function computeDraftDiff(
  live: LibhmkStatus,
  draft: LibhmkStatus,
  options: { travelMmByKey?: readonly number[] } = {},
): DraftDiffResult {
  const dirtyKeys = new Set<number>();
  const dirtyTabs = new Set<StudioDirtyTab>();
  const dirtyLayers: [boolean, boolean, boolean, boolean] = [false, false, false, false];
  const changes: DraftChangeItem[] = [];
  const ops: DraftWriteOp[] = [];
  const profile = draft.profile;

  const travelOf = (keyIdx: number) => options.travelMmByKey?.[keyIdx] ?? 4.0;
  let changeIdx = 0;
  const pushChange = (area: DraftChangeArea, tab: StudioDirtyTab, text: string, keys: number[] = []) => {
    changes.push({ id: `${area}-${changeIdx++}`, area, tab, text, keys });
    dirtyTabs.add(tab);
    for (const k of keys) dirtyKeys.add(k);
  };

  // 1. Global USB Options
  if (!optionsEq(live.options, draft.options)) {
    ops.push({ kind: 'set_options', options: { ...draft.options } });
    if (live.options.highPollingRateEnabled !== draft.options.highPollingRateEnabled) {
      pushChange(
        'options',
        'settings',
        `USB Polling Rate: ${live.options.highPollingRateEnabled ? '8 kHz' : '1 kHz'} → ${draft.options.highPollingRateEnabled ? '8 kHz' : '1 kHz'}`,
      );
    }
    if (live.options.xinputEnabled !== draft.options.xinputEnabled) {
      pushChange(
        'options',
        'gamepad',
        `XInput Analog Gamepad: ${draft.options.xinputEnabled ? 'Enabled' : 'Disabled'}`,
      );
    }
    if (
      live.options.highPollingRateEnabled === draft.options.highPollingRateEnabled &&
      live.options.xinputEnabled === draft.options.xinputEnabled
    ) {
      pushChange('options', 'settings', 'USB Global Options updated');
    }
  }

  // 1b. v2.14+ Performance Config (Anti-Touch, Hyper-Tachyon Priority Keys & v2.15 Tournament Safe)
  if (draft.perfConfig && !perfConfigEq(live.perfConfig, draft.perfConfig)) {
    const cleanPerf: LibhmkPerfConfig = {
      antiTouch: Boolean(draft.perfConfig.antiTouch),
      hyperTachyon: Boolean(draft.perfConfig.hyperTachyon),
      tournamentSafe: Boolean(draft.perfConfig.tournamentSafe),
      priorityKeys: sanitizePriorityKeys(draft.perfConfig.priorityKeys, true),
    };
    ops.push({ kind: 'set_perf_config', perfConfig: cleanPerf });
    const prevPerf = live.perfConfig ?? null;
    if (!prevPerf || prevPerf.antiTouch !== cleanPerf.antiTouch) {
      pushChange(
        'perf',
        'actuation',
        `False-touch prevention: ${cleanPerf.antiTouch ? 'ON (smooth rest shield)' : 'OFF (true 0.10 mm gaming)'}`,
      );
    }
    if (!prevPerf || Boolean(prevPerf.tournamentSafe) !== Boolean(cleanPerf.tournamentSafe)) {
      pushChange(
        'perf',
        'quick',
        `Tournament Safe Mode: ${cleanPerf.tournamentSafe ? 'ON (CS2 / Vanguard 1:1 — SOCD, Macros & multi-action DKS locked off)' : 'OFF'}`,
      );
    }
    if (
      !prevPerf ||
      prevPerf.hyperTachyon !== cleanPerf.hyperTachyon ||
      formatKeyList(sanitizePriorityKeys(prevPerf.priorityKeys, false)) !==
        formatKeyList(cleanPerf.priorityKeys)
    ) {
      const rate = estimateHyperTachyonRates(cleanPerf.priorityKeys);
      const muxCount = countPriorityMuxes(cleanPerf.priorityKeys);
      const keysText =
        cleanPerf.priorityKeys.length > 0
          ? `${formatKeyList(cleanPerf.priorityKeys)} (${muxCount}/4 mux · ~${rate.priorityKhz} kHz)`
          : 'no keys selected';
      pushChange(
        'perf',
        'actuation',
        `Tachyon 2.0: ${cleanPerf.hyperTachyon ? 'ON' : 'OFF'} · ${keysText}`,
        cleanPerf.priorityKeys,
      );
    }
  }

  // 2. Actuation & Rapid Trigger (max 15 keys per packet; prefer v2.15 ACT2 0xF2 when supported)
  const useActHd =
    Array.isArray(live.actuationHd) &&
    live.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS &&
    Array.isArray(draft.actuationHd) &&
    draft.actuationHd.length === LIBHMK_LIMITS.NUM_KEYS;
  if (useActHd) {
    const hdRanges = changedRanges(live.actuationHd!, draft.actuationHd!, 15, actuationHdEq);
    if (hdRanges.length > 0) {
      for (const r of hdRanges) {
        ops.push({
          kind: 'set_actuation_hd_range',
          profile,
          offset: r.start,
          slice: draft.actuationHd!.slice(r.start, r.start + r.length).map((a) => ({ ...a })),
        });
      }
      const actGroups = new Map<string, { keys: number[]; text: string }>();
      for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
        const a = live.actuationHd![k];
        const b = draft.actuationHd![k];
        if (actuationHdEq(a, b)) continue;
        dirtyKeys.add(k);
        const aMm = fiveUmToMm(a.act5um).toFixed(2);
        const bMm = fiveUmToMm(b.act5um).toFixed(2);
        const parts: string[] = [];
        if (a.act5um !== b.act5um) {
          parts.push(`Actuation ${aMm} mm → ${bMm} mm`);
        }
        if (
          a.rtDown5um !== b.rtDown5um ||
          a.rtUp5um !== b.rtUp5um ||
          a.continuous !== b.continuous
        ) {
          if (b.rtDown5um === 0) {
            parts.push('Rapid Trigger Off');
          } else {
            const dMm = fiveUmToMm(b.rtDown5um).toFixed(2);
            const uMm = fiveUmToMm(b.rtUp5um > 0 ? b.rtUp5um : b.rtDown5um).toFixed(2);
            parts.push(`RT ${dMm}/${uMm} mm${b.continuous ? ' (Continuous)' : ''}`);
          }
        }
        const sig = parts.join(' · ');
        const existing = actGroups.get(sig);
        if (existing) {
          existing.keys.push(k);
        } else {
          actGroups.set(sig, { keys: [k], text: sig });
        }
      }
      for (const { keys, text } of actGroups.values()) {
        const prefix = keys.length === 1 ? `Key ${keyLabel(keys[0])}` : `Keys ${formatKeyList(keys)}`;
        pushChange('actuation', 'actuation', `${prefix}: ${text}`, keys);
      }
    }
  } else {
    const actRanges = changedRanges(live.actuation, draft.actuation, 15, actuationEq);
    if (actRanges.length > 0) {
      for (const r of actRanges) {
        ops.push({
          kind: 'set_actuation_range',
          profile,
          offset: r.start,
          slice: draft.actuation.slice(r.start, r.start + r.length).map((a) => ({ ...a })),
        });
      }
      // Group plain-English actuation summaries by before -> after signature
      const actGroups = new Map<string, { keys: number[]; text: string }>();
      for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
        const a = live.actuation[k];
        const b = draft.actuation[k];
        if (actuationEq(a, b)) continue;
        dirtyKeys.add(k);
        const t = travelOf(k);
        const aMm = displayMmFor(a.actuationPoint, t).toFixed(2);
        const bMm = displayMmFor(b.actuationPoint, t).toFixed(2);
        const parts: string[] = [];
        if (a.actuationPoint !== b.actuationPoint) {
          parts.push(`Actuation ${aMm} mm → ${bMm} mm`);
        }
        if (a.rtDown !== b.rtDown || a.rtUp !== b.rtUp || a.continuous !== b.continuous) {
          if (b.rtDown === 0) {
            parts.push('Rapid Trigger Off');
          } else {
            const dMm = displayMmFor(b.rtDown, t).toFixed(2);
            const uMm = displayMmFor(b.rtUp, t).toFixed(2);
            parts.push(`RT ${dMm}/${uMm} mm${b.continuous ? ' (Continuous)' : ''}`);
          }
        }
        const sig = parts.join(' · ');
        const existing = actGroups.get(sig);
        if (existing) {
          existing.keys.push(k);
        } else {
          actGroups.set(sig, { keys: [k], text: sig });
        }
      }
      for (const { keys, text } of actGroups.values()) {
        const prefix = keys.length === 1 ? `Key ${keyLabel(keys[0])}` : `Keys ${formatKeyList(keys)}`;
        pushChange('actuation', 'actuation', `${prefix}: ${text}`, keys);
      }
    }
  }

  // 3. Keymap (4 layers x 61 keys, max 59 keys per packet)
  for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
    const kmRanges = changedRanges(live.keymaps[l], draft.keymaps[l], 59, (x, y) => x === y);
    if (kmRanges.length === 0) continue;
    dirtyLayers[l] = true;
    for (const r of kmRanges) {
      ops.push({
        kind: 'set_keymap_range',
        profile,
        layer: l,
        offset: r.start,
        slice: draft.keymaps[l].slice(r.start, r.start + r.length),
      });
    }
    const diffs: Array<{ key: number; oldKc: number; newKc: number }> = [];
    for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
      if (live.keymaps[l][k] !== draft.keymaps[l][k]) {
        diffs.push({ key: k, oldKc: live.keymaps[l][k], newKc: draft.keymaps[l][k] });
      }
    }
    const layerName = l === 0 ? 'Base L0' : `Fn L${l}`;
    if (diffs.length <= 4) {
      for (const d of diffs) {
        pushChange(
          'keymap',
          'remap',
          `Keymap (${layerName}) ${keyLabel(d.key)}: ${libhmkKeycodeName(d.oldKc)} → ${libhmkKeycodeName(d.newKc)}`,
          [d.key],
        );
      }
    } else {
      const keys = diffs.map((d) => d.key);
      pushChange(
        'keymap',
        'remap',
        `Keymap (${layerName}): ${diffs.length} keys changed (${formatKeyList(keys)})`,
        keys,
      );
    }
  }

  // 4. Macros (128 nodes, max 14 nodes per packet)
  const macRanges = changedRanges(live.macros, draft.macros, 14, macroNodeEq);
  if (macRanges.length > 0) {
    for (const r of macRanges) {
      ops.push({
        kind: 'set_macros_range',
        profile,
        startNode: r.start,
        nodes: draft.macros.slice(r.start, r.start + r.length).map((m) => ({ ...m })),
      });
    }
    const changedNodes = macRanges.reduce((acc, r) => acc + r.length, 0);
    const activeNodes = countUsedMacroNodes(draft.macros);
    pushChange(
      'macros',
      'remap',
      `Macros: ${changedNodes} node${changedNodes === 1 ? '' : 's'} updated (${activeNodes}/${LIBHMK_LIMITS.NUM_MACRO_NODES} used)`,
    );
  }

  // 5. Advanced Keys (32 slots, max 4 slots per packet)
  const advRanges = changedRanges(live.advancedKeys, draft.advancedKeys, 4, advancedKeyEq);
  if (advRanges.length > 0) {
    for (const r of advRanges) {
      ops.push({
        kind: 'set_advanced_keys_range',
        profile,
        startSlot: r.start,
        slots: draft.advancedKeys.slice(r.start, r.start + r.length).map(cloneAdvancedKey),
      });
    }
    for (let s = 0; s < LIBHMK_LIMITS.NUM_ADVANCED_KEYS; s++) {
      const oldAk = live.advancedKeys[s];
      const newAk = draft.advancedKeys[s];
      if (advancedKeyEq(oldAk, newAk)) continue;
      const keys: number[] = [];
      for (const ak of [oldAk, newAk]) {
        if (ak.data.kind !== 'none') {
          if (!keys.includes(ak.key)) keys.push(ak.key);
          if (ak.data.kind === 'null_bind' && !keys.includes(ak.data.secondaryKey)) {
            keys.push(ak.data.secondaryKey);
          }
          if (ak.layer < LIBHMK_LIMITS.NUM_LAYERS) dirtyLayers[ak.layer] = true;
        }
      }
      const desc =
        newAk.data.kind === 'none'
          ? `Advanced Key Slot #${s + 1}: Removed ${describeAdvancedKey(oldAk)}`
          : `Advanced Key Slot #${s + 1}: ${describeAdvancedKey(newAk)}`;
      pushChange('advanced', 'advanced', desc, keys);
    }
  }

  // 6. Gamepad Buttons (max 60 keys per packet) & Options
  const gpRanges = changedRanges(live.gamepadButtons, draft.gamepadButtons, 60, (x, y) => x === y);
  if (gpRanges.length > 0) {
    for (const r of gpRanges) {
      ops.push({
        kind: 'set_gamepad_buttons_range',
        profile,
        offset: r.start,
        slice: draft.gamepadButtons.slice(r.start, r.start + r.length),
      });
    }
    const keys: number[] = [];
    for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
      if (live.gamepadButtons[k] !== draft.gamepadButtons[k]) keys.push(k);
    }
    pushChange(
      'gamepad',
      'gamepad',
      `Gamepad Bindings: ${keys.length} key${keys.length === 1 ? '' : 's'} changed (${formatKeyList(keys)})`,
      keys,
    );
  }
  if (!gamepadOptionsEq(live.gamepadOptions, draft.gamepadOptions)) {
    ops.push({
      kind: 'set_gamepad_options',
      profile,
      options: {
        ...draft.gamepadOptions,
        analogCurve: draft.gamepadOptions.analogCurve.map(([x, y]) => [x, y]) as LibhmkGamepadOptions['analogCurve'],
      },
    });
    pushChange('gamepad', 'gamepad', 'Gamepad: Analog response curve / stick options updated');
  }

  // 7. RGB Lighting (per-key -> layers -> global state LAST to preserve presetId/baseMode)
  if (draft.rgb) {
    let wroteRgbCore = false;
    const perKeyRanges = changedRanges(live.rgbPerKey, draft.rgbPerKey, 20, rgbEq);
    if (perKeyRanges.length > 0) {
      for (const r of perKeyRanges) {
        ops.push({
          kind: 'set_rgb_per_key_range',
          offset: r.start,
          colors: draft.rgbPerKey.slice(r.start, r.start + r.length).map(cloneRgb),
        });
      }
      const keys: number[] = [];
      for (let k = 0; k < Math.min(live.rgbPerKey.length, draft.rgbPerKey.length); k++) {
        if (!rgbEq(live.rgbPerKey[k], draft.rgbPerKey[k])) keys.push(k);
      }
      pushChange(
        'lighting',
        'lighting',
        `Lighting Per-Key Paint: ${keys.length} key${keys.length === 1 ? '' : 's'} repainted (${formatKeyList(keys)})`,
        keys,
      );
      wroteRgbCore = true;
    }

    for (let i = 0; i < Math.min(live.rgbLayers.length, draft.rgbLayers.length); i++) {
      if (!rgbLayerEq(live.rgbLayers[i], draft.rgbLayers[i])) {
        ops.push({
          kind: 'set_rgb_layer',
          index: i,
          layer: {
            ...draft.rgbLayers[i],
            colorA: cloneRgb(draft.rgbLayers[i].colorA),
            colorB: cloneRgb(draft.rgbLayers[i].colorB),
          },
        });
        const fxName = RGB_FX_TYPES.find((f) => f.id === draft.rgbLayers[i].fxType)?.name ?? `FX ${draft.rgbLayers[i].fxType}`;
        pushChange('lighting', 'lighting', `Lighting Layer ${i + 1}: ${fxName} (opacity ${Math.round((draft.rgbLayers[i].opacity / 255) * 100)}%)`);
        wroteRgbCore = true;
      }
    }

    if (!rgbStateEq(live.rgb, draft.rgb) || wroteRgbCore) {
      ops.push({
        kind: 'set_rgb_state',
        state: {
          ...draft.rgb,
          baseColorA: cloneRgb(draft.rgb.baseColorA),
          baseColorB: cloneRgb(draft.rgb.baseColorB),
        },
      });
      if (!rgbStateEq(live.rgb, draft.rgb)) {
        const parts: string[] = [];
        if (!live.rgb || live.rgb.tachyonMode !== draft.rgb.tachyonMode) {
          parts.push(`Real Tachyon Mode ${draft.rgb.tachyonMode ? 'ON' : 'OFF'}`);
        }
        if (!live.rgb || live.rgb.brightness !== draft.rgb.brightness) {
          parts.push(`Brightness ${Math.round((draft.rgb.brightness / 255) * 100)}%`);
        }
        if (!live.rgb || live.rgb.brightnessUnlock !== draft.rgb.brightnessUnlock) {
          parts.push(`LED Rail Cap ${draft.rgb.brightnessUnlock ? '100% Unlocked' : '70% Safe Cap'}`);
        }
        if (!live.rgb || live.rgb.baseMode !== draft.rgb.baseMode) {
          const modeName = RGB_BASE_MODES.find((m) => m.id === draft.rgb!.baseMode)?.name ?? 'Custom';
          parts.push(`Base ${modeName}`);
        }
        if (
          live.rgb &&
          (!rgbEq(live.rgb.baseColorA, draft.rgb.baseColorA) ||
            !rgbEq(live.rgb.baseColorB, draft.rgb.baseColorB))
        ) {
          parts.push(`Color ${rgbHex(draft.rgb.baseColorA)}`);
        }
        pushChange('lighting', 'lighting', `Lighting: ${parts.join(' · ') || 'Global state updated'}`);
      }
    }
  }

  // 8. v2.09 Caps Lock & Fn Smart Indicators
  if (draft.indicators && !rgbIndicatorsEq(live.indicators, draft.indicators)) {
    const indCopy: LibhmkRgbIndicators = {
      ...draft.indicators,
      flags: computeRgbIndicatorsFlags(draft.indicators),
      capsColor: cloneRgb(draft.indicators.capsColor),
      fnLayerColors: [
        cloneRgb(draft.indicators.fnLayerColors[0]),
        cloneRgb(draft.indicators.fnLayerColors[1]),
        cloneRgb(draft.indicators.fnLayerColors[2]),
      ],
      groupNavColor: cloneRgb(draft.indicators.groupNavColor),
      groupFkeyColor: cloneRgb(draft.indicators.groupFkeyColor),
      groupMediaColor: cloneRgb(draft.indicators.groupMediaColor),
      groupSysColor: cloneRgb(draft.indicators.groupSysColor),
    };
    ops.push({ kind: 'set_rgb_indicators', indicators: indCopy });
    const parts: string[] = [];
    if (!live.indicators || live.indicators.capsEnabled !== indCopy.capsEnabled) {
      parts.push(`Caps Lock Indicator ${indCopy.capsEnabled ? 'enabled' : 'disabled'}`);
    }
    if (!live.indicators || live.indicators.fnEnabled !== indCopy.fnEnabled) {
      parts.push(`Fn Layer Indicator ${indCopy.fnEnabled ? 'enabled' : 'disabled'}`);
    }
    if (!live.indicators || live.indicators.showInTachyon !== indCopy.showInTachyon) {
      parts.push(`Show in Tachyon ${indCopy.showInTachyon ? 'ON' : 'OFF'}`);
    }
    pushChange(
      'indicators',
      'lighting',
      `Lighting Indicators: ${parts.join(' · ') || 'Indicator colors / flags updated'}`,
    );
  }

  return {
    isDirty: ops.length > 0,
    changeCount: changes.length,
    dirtyKeys,
    dirtyTabs,
    dirtyLayers,
    changes,
    ops,
  };
}

function describeOp(op: DraftWriteOp): string {
  switch (op.kind) {
    case 'set_options':
      return 'Writing global USB options…';
    case 'set_perf_config':
      return 'Writing performance config (Anti-Touch / Tachyon 2.0 / Tournament Safe)…';
    case 'set_actuation_range':
      return `Writing actuation range (${op.offset}..${op.offset + op.slice.length - 1})…`;
    case 'set_actuation_hd_range':
      return `Writing 0.01 mm HD actuation range (${op.offset}..${op.offset + op.slice.length - 1})…`;
    case 'set_keymap_range':
      return `Writing keymap L${op.layer} (${op.offset}..${op.offset + op.slice.length - 1})…`;
    case 'set_advanced_keys_range':
      return `Writing advanced keys (${op.startSlot}..${op.startSlot + op.slots.length - 1})…`;
    case 'set_macros_range':
      return `Writing macro nodes (${op.startNode}..${op.startNode + op.nodes.length - 1})…`;
    case 'set_gamepad_buttons_range':
      return `Writing gamepad bindings (${op.offset}..${op.offset + op.slice.length - 1})…`;
    case 'set_gamepad_options':
      return 'Writing gamepad curve & options…';
    case 'set_rgb_per_key_range':
      return `Writing per-key RGB (${op.offset}..${op.offset + op.colors.length - 1})…`;
    case 'set_rgb_layer':
      return `Writing RGB layer ${op.index + 1}…`;
    case 'set_rgb_state':
      return 'Writing global RGB state…';
    case 'set_rgb_indicators':
      return 'Writing LeiifaMLv2 Caps/Fn RGB indicators…';
  }
}

/**
 * Executes ONLY the minimal batched ranged write operations from `live -> draft`
 * under `withExclusiveLock` (pausing 60 Hz depth polling for the entire write).
 */
export async function applyDiff(
  target: LibhmkWriteTarget,
  live: LibhmkStatus,
  draft: LibhmkStatus,
  onProgress?: (progress: ApplyDiffProgress) => void,
): Promise<ApplyDiffResult> {
  for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
    if (live.keymaps[l] && draft.keymaps[l]) {
      validateKeymapSpBoot(live.keymaps[l], draft.keymaps[l]);
    }
  }
  const diff = computeDraftDiff(live, draft);
  if (diff.ops.length === 0) {
    return {
      appliedOps: 0,
      writtenAreas: [],
      updatedLive: cloneLibhmkStatus(live),
    };
  }

  const areas = new Set<DraftChangeArea>();
  for (const ch of diff.changes) {
    areas.add(ch.area);
  }

  await target.withExclusiveLock(async () => {
    const total = diff.ops.length;
    for (let i = 0; i < total; i++) {
      const op = diff.ops[i];
      onProgress?.({ current: i + 1, total, op, message: describeOp(op) });
      switch (op.kind) {
        case 'set_options':
          await target.setOptions(op.options);
          break;
        case 'set_perf_config':
          await target.setPerfConfig(op.perfConfig);
          break;
        case 'set_actuation_range':
          await target.setActuationRange(op.profile, op.offset, op.slice);
          break;
        case 'set_actuation_hd_range':
          if (target.setActuationHdRange) {
            await target.setActuationHdRange(op.profile, op.offset, op.slice);
          } else {
            await target.setActuationRange(
              op.profile,
              op.offset,
              op.slice.map((hd) => actuationHdToLegacy(hd, 3.5)),
            );
          }
          break;
        case 'set_keymap_range':
          await target.setKeymapRange(op.profile, op.layer, op.offset, op.slice);
          break;
        case 'set_advanced_keys_range':
          await target.setAdvancedKeysRange(op.profile, op.startSlot, op.slots);
          break;
        case 'set_macros_range':
          await target.setMacrosRange(op.profile, op.startNode, op.nodes);
          break;
        case 'set_gamepad_buttons_range':
          await target.setGamepadButtonsRange(op.profile, op.offset, op.slice);
          break;
        case 'set_gamepad_options':
          await target.setGamepadOptions(op.profile, op.options);
          break;
        case 'set_rgb_per_key_range':
          await target.setRgbPerKeyRange(op.offset, op.colors);
          break;
        case 'set_rgb_layer':
          await target.setRgbLayer(op.index, op.layer);
          break;
        case 'set_rgb_state':
          await target.setRgbState(op.state);
          break;
        case 'set_rgb_indicators':
          await target.setRgbIndicators(op.indicators);
          break;
      }
    }
  });

  return {
    appliedOps: diff.ops.length,
    writtenAreas: Array.from(areas),
    updatedLive: cloneLibhmkStatus(draft),
  };
}

// ---------------------------------------------------------------------------
// 128-Node Macro Linked-List Pool Helpers (matches `libhmk_ui.rs:41-64`)
// ---------------------------------------------------------------------------

export interface MacroStep {
  keycode: number;
  /** 1 = Press, 2 = Tap, 3 = Release */
  action: number;
  /** Delay in ms (`0..8191`) */
  delay: number;
}

export function countUsedMacroNodes(nodes: readonly LibhmkMacroNode[]): number {
  let count = 0;
  for (const n of nodes) {
    if (n.action !== 0) count += 1;
  }
  return count;
}

export function readMacroChain(nodes: readonly LibhmkMacroNode[], head: number): MacroStep[] {
  const out: MacroStep[] = [];
  const visited = new Set<number>();
  let cur = head;
  while (cur >= 0 && cur < nodes.length && !visited.has(cur)) {
    visited.add(cur);
    const n = nodes[cur];
    if (n.action !== 0) {
      out.push({ keycode: n.keycode, action: n.action, delay: n.delay });
    }
    if (n.next === LIBHMK_LIMITS.MACRO_NODE_NONE) break;
    cur = n.next;
  }
  return out;
}

export function freeMacroChain(nodes: LibhmkMacroNode[], head: number): void {
  const visited = new Set<number>();
  let cur = head;
  while (cur >= 0 && cur < nodes.length && !visited.has(cur)) {
    visited.add(cur);
    const next = nodes[cur].next;
    nodes[cur] = { keycode: 0, action: 0, delay: 0, next: LIBHMK_LIMITS.MACRO_NODE_NONE };
    if (next === LIBHMK_LIMITS.MACRO_NODE_NONE) break;
    cur = next;
  }
}

/**
 * Allocates free nodes from the 128-node pool and links `steps` together.
 * Returns the head node index (`0..127`), or `0xFF` (`MACRO_NODE_NONE`) if `steps` is empty.
 * Throws if fewer than `steps.length` free nodes are available.
 */
export function allocateMacroChain(
  nodes: LibhmkMacroNode[],
  steps: readonly MacroStep[],
  existingHead?: number,
): number {
  if (existingHead !== undefined && existingHead < nodes.length) {
    freeMacroChain(nodes, existingHead);
  }
  if (steps.length === 0) {
    return LIBHMK_LIMITS.MACRO_NODE_NONE;
  }
  const freeIndices: number[] = [];
  for (let i = 0; i < nodes.length && freeIndices.length < steps.length; i++) {
    if (nodes[i].action === 0) {
      freeIndices.push(i);
    }
  }
  if (freeIndices.length < steps.length) {
    throw new Error(
      `Not enough free macro nodes (need ${steps.length}, available ${freeIndices.length} of ${nodes.length})`,
    );
  }
  for (let i = 0; i < steps.length; i++) {
    const idx = freeIndices[i];
    const next = i + 1 < steps.length ? freeIndices[i + 1] : LIBHMK_LIMITS.MACRO_NODE_NONE;
    nodes[idx] = {
      keycode: steps[i].keycode & 0xff,
      action: Math.max(1, Math.min(3, steps[i].action)),
      delay: Math.max(0, Math.min(0x1fff, Math.round(steps[i].delay))),
      next,
    };
  }
  return freeIndices[0];
}

// ---------------------------------------------------------------------------
// Fn Layer Helpers (Add / Delete Fn Layer on 4-layer keymaps)
// ---------------------------------------------------------------------------

/** Returns true if layer `1..3` has any non-transparent binding or a trigger key on Layer 0. */
export function isFnLayerActive(status: LibhmkStatus, layer: number): boolean {
  if (layer === 0) return true;
  if (layer < 1 || layer >= LIBHMK_LIMITS.NUM_LAYERS) return false;
  const triggerKc = 0xc0 + layer; // 0xC1 = Fn L1, 0xC2 = Fn L2, 0xC3 = Fn L3
  if (status.keymaps[0].includes(triggerKc)) return true;
  return status.keymaps[layer].some((kc) => kc !== 0x00 && kc !== 0x01);
}

/**
 * Adds/activates an Fn layer (`1..3`) by resetting it to transparent (`0x01`)
 * and optionally binding a trigger key (`0xC1`/`0xC2`/`0xC3`) on Base Layer 0.
 */
export function addFnLayer(
  draft: LibhmkStatus,
  layer: number,
  triggerKeyIndex?: number,
): void {
  if (layer < 1 || layer >= LIBHMK_LIMITS.NUM_LAYERS) return;
  if (triggerKeyIndex !== undefined && triggerKeyIndex >= 0 && triggerKeyIndex < LIBHMK_LIMITS.NUM_KEYS) {
    draft.keymaps[0][triggerKeyIndex] = 0xc0 + layer;
  }
  // Ensure layer array has 61 entries (default transparent 0x01)
  if (!draft.keymaps[layer] || draft.keymaps[layer].length !== LIBHMK_LIMITS.NUM_KEYS) {
    draft.keymaps[layer] = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(0x01);
  }
}

/**
 * Deletes an Fn layer (`1..3`): clears all bindings back to transparent (`0x01`,
 * preserving any factory `SP_BOOT 0xD4` slot), removes layer trigger keycodes
 * (`0xC0 + layer`) on Layer 0, and clears advanced keys assigned to that layer.
 */
export function deleteFnLayer(draft: LibhmkStatus, layer: number): void {
  if (layer < 1 || layer >= LIBHMK_LIMITS.NUM_LAYERS) return;
  const triggerKc = 0xc0 + layer;
  for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
    if (draft.keymaps[0][k] === triggerKc) {
      draft.keymaps[0][k] = 0x00;
    }
    if (draft.keymaps[layer][k] !== 0xd4) {
      draft.keymaps[layer][k] = 0x01;
    }
  }
  for (let s = 0; s < draft.advancedKeys.length; s++) {
    const ak = draft.advancedKeys[s];
    if (ak.layer === layer && ak.data.kind !== 'none') {
      if (ak.data.kind === 'macro') {
        freeMacroChain(draft.macros, ak.data.head);
      }
      draft.advancedKeys[s] = { layer: 0, key: 0, data: { kind: 'none' } };
    }
  }
}
