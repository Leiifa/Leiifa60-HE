/**
 * Interactive Demo Mode controller for visitors without a plugged-in keyboard.
 *
 * Supports seamless switching between:
 * - `'custom'`     — Custom libhmk v2.11 (4 realistic profiles, live Board Health telemetry,
 *                    61-key live press-depth physics driven by physical keyboard keydown/keyup
 *                    or on-screen clicks)
 * - `'stock'`      — Stock HE 1.01 (373B:1122) with realistic `stock-default.json` backup
 * - `'bootloader'` — DuckBread IAP Bootloader (373B:210D) recovery preview
 */

import { HEALTH_FEAT_FLAGS, LIBHMK_LIMITS, RGB_IND_FLAGS, type ConnectableMode } from './constants';
import {
  backupProfileToStatus,
  buildLibhmkBackupFromProfiles,
  parseAndValidateLibhmkBackup,
  type LibhmkBackup,
} from './backup';
import { cloneAdvancedKey, cloneLibhmkStatus } from './draft';
import {
  detectCustomReleaseVersion,
  getLibhmkMetadata,
  mmToDistFor,
  type AnalogKeySample,
  type BoardHealth,
  type BoardHealthExt,
  type BoardHealthMeasurement,
  type LibhmkActuation,
  type LibhmkActuationHd,
  type LibhmkAdvancedKey,
  type LibhmkGamepadOptions,
  type LibhmkKeyCalInfo,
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
  computeRgbIndicatorsFlags,
  countPriorityMuxes,
  mmToFiveUm,
  rgbPresetConfig,
  sanitizePriorityKeys,
  sanitizeSwitchType,
  validateAdvancedKeySpBoot,
  validateMacroNodeSpBoot,
  type LibhmkWriteTarget,
} from './libhmkWrite';
import type { StudioLocalPrefs } from './localPrefs';

/** Mapping from browser `KeyboardEvent.code` to exact MAD60 HE V2 key index (`0..60`). */
export const DOM_CODE_TO_KEY_INDEX: Readonly<Record<string, number>> = {
  // Row 0 (0..13)
  Escape: 0,
  Backquote: 0,
  Digit1: 1,
  Digit2: 2,
  Digit3: 3,
  Digit4: 4,
  Digit5: 5,
  Digit6: 6,
  Digit7: 7,
  Digit8: 8,
  Digit9: 9,
  Digit0: 10,
  Minus: 11,
  Equal: 12,
  Backspace: 13,
  // Row 1 (14..27)
  Tab: 14,
  KeyQ: 15,
  KeyW: 16,
  KeyE: 17,
  KeyR: 18,
  KeyT: 19,
  KeyY: 20,
  KeyU: 21,
  KeyI: 22,
  KeyO: 23,
  KeyP: 24,
  BracketLeft: 25,
  BracketRight: 26,
  Backslash: 27,
  // Row 2 (28..40) — empty matrix slot (2,12) skipped
  CapsLock: 28,
  KeyA: 29,
  KeyS: 30,
  KeyD: 31,
  KeyF: 32,
  KeyG: 33,
  KeyH: 34,
  KeyJ: 35,
  KeyK: 36,
  KeyL: 37,
  Semicolon: 38,
  Quote: 39,
  Enter: 40,
  // Row 3 (41..52)
  ShiftLeft: 41,
  KeyZ: 42,
  KeyX: 43,
  KeyC: 44,
  KeyV: 45,
  KeyB: 46,
  KeyN: 47,
  KeyM: 48,
  Comma: 49,
  Period: 50,
  Slash: 51,
  ShiftRight: 52,
  // Row 4 (53..60)
  ControlLeft: 53,
  MetaLeft: 54,
  AltLeft: 55,
  Space: 56,
  AltRight: 57,
  ContextMenu: 58,
  ControlRight: 59,
  MetaRight: 60,
};

export interface DemoStockBackup {
  device: string;
  he_version: string;
  switch_types: number[];
  actuation: number[];
  rt: { on: boolean; press: number; release: number }[];
  deadzone: { top: number; bottom: number };
  keymap: number[][];
  competitive_mode: boolean;
  false_touch_prevention: boolean;
  features: {
    rgb_area: number;
    wasd_swap: boolean;
    mac_mode: boolean;
    win_lock: boolean;
    nkro: boolean;
  };
  lighting: {
    light_info: {
      effect: string;
      speed: number;
      color: string;
      brightness: number;
    };
    custom_colors: {
      rows: string[][];
    };
  };
}

export interface DemoProfileSummary {
  readonly index: number;
  readonly name: string;
  readonly tagline: string;
}

export const DEMO_PROFILES: readonly DemoProfileSummary[] = [
  { index: 0, name: 'P1 · Esports FPS', tagline: '0.40 mm WASD · Continuous RT 0.15 mm · Rappy Snappy A/D · 8 kHz' },
  { index: 1, name: 'P2 · Tachyon Pro', tagline: '0.30 mm WASD · Real Tachyon Mode ON (0 SPI) · 8 kHz' },
  { index: 2, name: 'P3 · Typing Studio', tagline: '2.00 mm tactile curve · Caps Tap-Hold Esc/Ctrl · Deep Teal' },
  { index: 3, name: 'P4 · Analog Racing', tagline: 'XInput Analog Joystick on WASD · Progressive Curve · Synthwave' },
];

export interface DemoModeState {
  readonly mode: ConnectableMode;
  readonly productName: string;
  readonly customProfile: number;
  readonly customStatus: LibhmkStatus;
  readonly stockHeVersion: string;
  readonly stockBackup: DemoStockBackup;
  readonly bootloaderInfo: {
    readonly vidPid: string;
    readonly appBaseHex: string;
    readonly bootloaderProtectedRange: string;
  };
}

const DEFAULT_BASE_KEYMAP_L0: readonly number[] = [
  0x27, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x2b, 0x2c, 0x28,
  0x29, 0x12, 0x18, 0x06, 0x13, 0x15, 0x1a, 0x16, 0x0a, 0x10, 0x11, 0x2d, 0x2e, 0x2f,
  0x37, 0x02, 0x14, 0x05, 0x07, 0x08, 0x09, 0x0b, 0x0c, 0x0d, 0x31, 0x32, 0x26,
  0x7c, 0x1b, 0x19, 0x04, 0x17, 0x03, 0x0f, 0x0e, 0x34, 0x35, 0x36, 0x80,
  0x7b, 0x7e, 0x7d, 0x2a, 0x81, 0x63, 0x7f, 0xc1,
];

function makeDefaultKeymaps(): number[][] {
  const l0 = [...DEFAULT_BASE_KEYMAP_L0];
  const l1 = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(0x01);
  // Fn Layer 1: F1..F12 on number row, arrows on WASD, Profile P1..P4 on 1..4/Z..V
  for (let i = 0; i < 12; i++) l1[1 + i] = 0x38 + i;
  l1[0] = 0x33; // `
  l1[13] = 0x4a; // Del
  l1[16] = 0x50; // Up
  l1[29] = 0x4e; // Left
  l1[30] = 0x4f; // Down
  l1[31] = 0x4d; // Right
  l1[42] = 0xc8; // Prof 1
  l1[43] = 0xc9; // Prof 2
  l1[44] = 0xca; // Prof 3
  l1[45] = 0xcb; // Prof 4
  const l2 = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(0x01);
  const l3 = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(0x01);
  return [l0, l1, l2, l3];
}

function defaultIndicators(): LibhmkRgbIndicators {
  return {
    flags: RGB_IND_FLAGS.DEFAULT_FLAGS,
    capsEnabled: true,
    fnEnabled: true,
    smartGroups: true,
    dimUnmapped: true,
    showInTachyon: true,
    activeProfileHighlight: true,
    capsColor: { r: 0xff, g: 0xff, b: 0xff },
    fnLayerColors: [
      { r: 0x00, g: 0xd4, b: 0xff },
      { r: 0xc0, g: 0x84, b: 0xfc },
      { r: 0x34, g: 0xd3, b: 0x99 },
    ],
    groupNavColor: { r: 0xff, g: 0xc4, b: 0x00 },
    groupFkeyColor: { r: 0x38, g: 0xbd, b: 0xf8 },
    groupMediaColor: { r: 0x34, g: 0xd3, b: 0x99 },
    groupSysColor: { r: 0xc0, g: 0x84, b: 0xfc },
  };
}

function emptyRgbLayer(): LibhmkRgbLayer {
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

function makeDefaultKeyCal(): LibhmkKeyCalInfo[] {
  return Array.from({ length: LIBHMK_LIMITS.NUM_KEYS }, (_, idx) => {
    const baseSpan = 1220 + ((idx * 17) % 60);
    return {
      liveSpan: baseSpan + 4,
      savedSpan: baseSpan,
      isSaved: true,
      isUnsavedExpansion: false,
      needsCalibration: false,
    };
  });
}

function makeEmptyAdvancedKeys(): LibhmkAdvancedKey[] {
  return Array.from({ length: LIBHMK_LIMITS.NUM_ADVANCED_KEYS }, () => ({
    layer: 0,
    key: 0,
    data: { kind: 'none' },
  }));
}

function makeEmptyMacros(): LibhmkMacroNode[] {
  return Array.from({ length: LIBHMK_LIMITS.NUM_MACRO_NODES }, () => ({
    keycode: 0,
    action: 0,
    delay: 0,
    next: LIBHMK_LIMITS.MACRO_NODE_NONE,
  }));
}

function makeDefaultDemoHealthExt(
  activePrioMuxes = 3,
  tournamentActive = false,
): BoardHealthExt {
  let flags =
    HEALTH_FEAT_FLAGS.ACT2_HD |
    HEALTH_FEAT_FLAGS.SOF_PHASE_LOCK |
    HEALTH_FEAT_FLAGS.PVM_2V9_GUARD |
    HEALTH_FEAT_FLAGS.TOURNAMENT_SAFE_AVAIL |
    HEALTH_FEAT_FLAGS.MUX_BLEED_SHIELD |
    HEALTH_FEAT_FLAGS.WL_DEBOUNCE |
    HEALTH_FEAT_FLAGS.SOF_LOCKED_NOW;
  if (tournamentActive) flags |= HEALTH_FEAT_FLAGS.TOURNAMENT_ACTIVE;
  return {
    scanToUsbUs: 18,
    sofJitterUsX10: 6,
    minVddaMv: 3294,
    wlEraseCount: 42,
    pvmBrownoutCount: 0,
    fwFeatureFlags: flags,
    activePrioMuxes,
    vddaScaleQ15: 32768,
    thermalSpanPpm: -240,
    reservedExt: 0,
  };
}

function makeDefaultDemoHealth(
  frameSeq = 124_800,
  activePrioMuxes = 3,
  tournamentActive = false,
): BoardHealth {
  return {
    vddaMv: 3308,
    pb0Adc: 2485,
    pa4Adc: 3054,
    tempDeciC: 358,
    sysclkMhz: 168,
    brownoutActive: false,
    fwMinor: 15,
    frameSeq,
    ext: makeDefaultDemoHealthExt(activePrioMuxes, tournamentActive),
  };
}

function makeDemoActPair(
  actMm: number,
  rtDownMm: number,
  rtUpMm: number,
  continuous: boolean,
  travelMm = 3.5,
): { leg: LibhmkActuation; hd: LibhmkActuationHd } {
  const hd: LibhmkActuationHd = {
    act5um: Math.max(2, mmToFiveUm(actMm, travelMm)),
    rtDown5um: rtDownMm > 0 ? Math.max(1, mmToFiveUm(rtDownMm, travelMm)) : 0,
    rtUp5um: rtDownMm > 0 && rtUpMm > 0 ? Math.max(1, mmToFiveUm(rtUpMm, travelMm)) : 0,
    continuous,
  };
  return { leg: actuationHdToLegacy(hd, travelMm), hd };
}

function buildDemoProfileStatus(profileIndex: number): LibhmkStatus {
  const profile = Math.max(0, Math.min(3, profileIndex));
  // Real Custom v2.15 hardware reports libhmk HID protocol 0x0108 ('v1.08') on CMD 0x00
  const version = 0x0108;
  const DEFAULT_TRAVEL_MM = 3.5;
  const defaultPair = makeDemoActPair(1.6, 0, 0, false, DEFAULT_TRAVEL_MM);
  const actuation: LibhmkActuation[] = Array.from({ length: LIBHMK_LIMITS.NUM_KEYS }, () => ({
    ...defaultPair.leg,
  }));
  const actuationHd: LibhmkActuationHd[] = Array.from({ length: LIBHMK_LIMITS.NUM_KEYS }, () => ({
    ...defaultPair.hd,
  }));
  const setActMm = (k: number, actMm: number, rtDownMm: number, rtUpMm: number, continuous: boolean) => {
    const pair = makeDemoActPair(actMm, rtDownMm, rtUpMm, continuous, DEFAULT_TRAVEL_MM);
    actuation[k] = pair.leg;
    actuationHd[k] = pair.hd;
  };
  const advancedKeys = makeEmptyAdvancedKeys();
  const macros = makeEmptyMacros();
  const gamepadButtons = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(0);
  const gamepadOptions: LibhmkGamepadOptions = {
    analogCurve: [
      [10, 0],
      [90, 85],
      [170, 170],
      [245, 255],
    ],
    keyboardEnabled: true,
    gamepadOverride: true,
    squareJoystick: false,
    snappyJoystick: true,
  };

  let rgb: LibhmkRgbGlobalState = {
    brightness: 166,
    brightnessUnlock: false,
    tachyonMode: false,
    presetId: 0,
    baseMode: 1,
    baseDir: 0,
    baseColorA: { r: 0x90, g: 0x5c, b: 0x00 },
    baseColorB: { r: 0x90, g: 0x5c, b: 0x00 },
  };
  const rgbLayers: LibhmkRgbLayer[] = [
    {
      fxType: 6,
      blend: 0,
      dir: 0,
      speed: 128,
      width: 128,
      opacity: 255,
      colorA: { r: 0xff, g: 0xc4, b: 0x00 },
      colorB: { r: 0xff, g: 0xff, b: 0xff },
    },
    emptyRgbLayer(),
    emptyRgbLayer(),
    emptyRgbLayer(),
  ];
  const rgbPerKey: RgbColor[] = Array.from({ length: LIBHMK_LIMITS.RGB_LED_COUNT }, () => ({
    r: 0x22,
    g: 0x26,
    b: 0x30,
  }));

  const wasdKeys = [16, 29, 30, 31];
  const fpsKeys = [16, 29, 30, 31, 17, 18, 41, 53, 56];

  let xinputEnabled = false;
  let highPollingRateEnabled = true;

  if (profile === 0) {
    // P1: Esports FPS (Rapid Trigger + Rappy Snappy)
    for (const k of fpsKeys) {
      setActMm(k, 0.4, 0.15, 0.15, true);
      rgbPerKey[k] = { r: 0xf3, g: 0xd6, b: 0x60 };
    }
    advancedKeys[0] = {
      layer: 0,
      key: 29, // A
      data: { kind: 'null_bind', secondaryKey: 31 /* D */, behavior: 4 /* Rappy Snappy */, bottomOutPoint: 220 },
    };
  } else if (profile === 1) {
    // P2: Tachyon Tournament
    for (const k of fpsKeys) {
      setActMm(k, 0.3, 0.1, 0.1, true);
    }
    rgb = {
      brightness: 140,
      brightnessUnlock: false,
      tachyonMode: true,
      presetId: 6,
      baseMode: 1,
      baseDir: 0,
      baseColorA: { r: 0xff, g: 0xb8, b: 0x20 },
      baseColorB: { r: 0xff, g: 0xb8, b: 0x20 },
    };
    rgbLayers[0] = emptyRgbLayer();
    advancedKeys[0] = {
      layer: 0,
      key: 29,
      data: { kind: 'null_bind', secondaryKey: 31, behavior: 0 /* SOCD Last Input */, bottomOutPoint: 230 },
    };
  } else if (profile === 2) {
    // P3: Typing Studio
    for (let k = 0; k < LIBHMK_LIMITS.NUM_KEYS; k++) {
      setActMm(k, 2.0, 0, 0, false);
    }
    highPollingRateEnabled = false;
    rgb = {
      brightness: 166,
      brightnessUnlock: false,
      tachyonMode: false,
      presetId: 1,
      baseMode: 1,
      baseDir: 0,
      baseColorA: { r: 0x08, g: 0x60, b: 0x70 },
      baseColorB: { r: 0x08, g: 0x60, b: 0x70 },
    };
    rgbLayers[0] = {
      fxType: 6,
      blend: 0,
      dir: 0,
      speed: 128,
      width: 128,
      opacity: 255,
      colorA: { r: 0x00, g: 0xff, b: 0xcc },
      colorB: { r: 0xff, g: 0xd0, b: 0x00 },
    };
    advancedKeys[0] = {
      layer: 0,
      key: 28, // Caps Lock -> Tap Esc / Hold L-Ctrl
      data: { kind: 'tap_hold', tapKeycode: 0x27, holdKeycode: 0x7b, tappingTerm: 180, holdOnOtherKeyPress: true },
    };
  } else {
    // P4: Analog Racing / XInput
    xinputEnabled = true;
    for (const k of wasdKeys) {
      setActMm(k, 0.8, 0.2, 0.2, false);
    }
    gamepadButtons[16] = 16; // W -> L-Stick Up
    gamepadButtons[30] = 17; // S -> L-Stick Down
    gamepadButtons[29] = 18; // A -> L-Stick Left
    gamepadButtons[31] = 19; // D -> L-Stick Right
    gamepadButtons[41] = 24; // L-Shift -> LT Analog
    gamepadButtons[56] = 25; // Space -> RT Analog
    rgb = {
      brightness: 166,
      brightnessUnlock: false,
      tachyonMode: false,
      presetId: 4,
      baseMode: 2,
      baseDir: 0,
      baseColorA: { r: 0xff, g: 0x1e, b: 0x8e },
      baseColorB: { r: 0x00, g: 0xd4, b: 0xff },
    };
    rgbLayers[0] = {
      fxType: 5,
      blend: 1,
      dir: 4,
      speed: 144,
      width: 36,
      opacity: 255,
      colorA: { r: 0xff, g: 0xe0, b: 0x40 },
      colorB: { r: 0x40, g: 0x10, b: 0x60 },
    };
  }

  const indicators = defaultIndicators();
  const keyCal = makeDefaultKeyCal();
  const switchTypes = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(LIBHMK_LIMITS.SWITCH_TYPE_DEFAULT);
  const perfConfig: LibhmkPerfConfig =
    profile === 0
      ? { antiTouch: false, hyperTachyon: true, tournamentSafe: false, priorityKeys: [16, 29, 30, 31] }
      : profile === 1
        ? { antiTouch: false, hyperTachyon: true, tournamentSafe: false, priorityKeys: [37, 39] }
        : profile === 2
          ? { antiTouch: true, hyperTachyon: false, tournamentSafe: false, priorityKeys: [] }
          : { antiTouch: false, hyperTachyon: false, tournamentSafe: false, priorityKeys: [16, 29, 30, 31] };
  const health = makeDefaultDemoHealth(
    124_800,
    perfConfig.hyperTachyon ? countPriorityMuxes(perfConfig.priorityKeys) : 0,
    Boolean(perfConfig.tournamentSafe),
  );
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
    versionString: detected.releaseVersion,
    protocolVersion: detected.protocolVersion,
    profile,
    metadata: getLibhmkMetadata(),
    options: {
      xinputEnabled,
      highPollingRateEnabled,
      rawExtra: 0,
    },
    keymaps: makeDefaultKeymaps(),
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
    measuredScanHz: 5245,
    perfConfig,
  };
}

/** Builds a realistic Stock HE 1.01 `stock-default.json` backup matching desktop schema (70 matrix slots). */
export function createDemoStockBackup(): DemoStockBackup {
  const MATRIX_KEYS = 70; // 5 rows x 14 cols (slot (2,12) = index 40 is empty)
  const switchTypes = new Array<number>(MATRIX_KEYS).fill(4);
  const actuation = new Array<number>(MATRIX_KEYS).fill(1.5);
  // Highlight WASD on matrix positions (1,2)=16, (2,1)=29, (2,2)=30, (2,3)=31
  actuation[16] = 0.5;
  actuation[29] = 0.5;
  actuation[30] = 0.5;
  actuation[31] = 0.5;
  const rt = Array.from({ length: MATRIX_KEYS }, (_, idx) => {
    const isWasd = idx === 16 || idx === 29 || idx === 30 || idx === 31;
    return isWasd ? { on: true, press: 0.2, release: 0.2 } : { on: false, press: 0.3, release: 0.3 };
  });
  const emptyLayer = new Array<number>(MATRIX_KEYS).fill(0);
  const customColorRows = Array.from({ length: 5 }, () =>
    Array.from({ length: 14 }, () => '#f3d660'),
  );
  return {
    device: 'MAD60 HE V2 (Demo)',
    he_version: '1.01',
    switch_types: switchTypes,
    actuation,
    rt,
    deadzone: { top: 0.1, bottom: 0.1 },
    keymap: [[...emptyLayer], [...emptyLayer], [...emptyLayer], [...emptyLayer]],
    competitive_mode: true,
    false_touch_prevention: false,
    features: {
      rgb_area: 0,
      wasd_swap: false,
      mac_mode: false,
      win_lock: false,
      nkro: true,
    },
    lighting: {
      light_info: {
        effect: 'solid',
        speed: 128,
        color: '#f3d660',
        brightness: 180,
      },
      custom_colors: {
        rows: customColorRows,
      },
    },
  };
}

export type DemoStateListener = (state: DemoModeState) => void;
export type DemoDepthListener = (samples: AnalogKeySample[]) => void;

export class DemoController implements LibhmkWriteTarget {
  private mode: ConnectableMode;
  private customProfile = 0;
  private readonly profiles: LibhmkStatus[];
  private readonly stockBackup: DemoStockBackup;
  private readonly targetDepthMm = new Float32Array(LIBHMK_LIMITS.NUM_KEYS);
  private readonly currentDepthMm = new Float32Array(LIBHMK_LIMITS.NUM_KEYS);
  private readonly stateListeners = new Set<DemoStateListener>();
  private readonly depthListeners = new Set<DemoDepthListener>();
  private loopTimer: ReturnType<typeof setInterval> | null = null;
  private detachKeyboard: (() => void) | null = null;
  private started = false;
  private intervalMs = 16;

  private demoHealthTick = 0;

  constructor(initialMode: ConnectableMode = 'custom') {
    this.mode = initialMode;
    this.profiles = [0, 1, 2, 3].map((p) => buildDemoProfileStatus(p));
    this.stockBackup = createDemoStockBackup();
  }

  getState(): DemoModeState {
    const productName =
      this.mode === 'custom'
        ? 'MAD60 HE V2 · LeiifaMLv2 v2.15 (Demo)'
        : this.mode === 'stock'
          ? 'MAD60 HE V2 · Stock HE 1.01 (Demo)'
          : 'DuckBread IAP Bootloader 373B:210D (Demo)';
    return {
      mode: this.mode,
      productName,
      customProfile: this.customProfile,
      customStatus: cloneLibhmkStatus(this.profiles[this.customProfile]),
      stockHeVersion: '1.01',
      stockBackup: this.stockBackup,
      bootloaderInfo: {
        vidPid: '373B:210D',
        appBaseHex: '0x08010000',
        bootloaderProtectedRange: '0x08000000..0x08007FFF',
      },
    };
  }

  getStatus(): LibhmkStatus {
    return cloneLibhmkStatus(this.profiles[this.customProfile]);
  }

  getAllProfileStatuses(): LibhmkStatus[] {
    return this.profiles.map((p) => cloneLibhmkStatus(p));
  }

  getMockStockBackup(): DemoStockBackup {
    return this.stockBackup;
  }

  // -------------------------------------------------------------------------
  // LibhmkWriteTarget implementation (in-memory editable Demo Mode)
  // -------------------------------------------------------------------------

  async withExclusiveLock<T>(fn: () => Promise<T>): Promise<T> {
    return await fn();
  }

  private syncGlobalAcrossProfiles(): void {
    const cur = this.profiles[this.customProfile];
    for (const p of this.profiles) {
      p.options = { ...cur.options };
      p.rgb = cur.rgb
        ? { ...cur.rgb, baseColorA: { ...cur.rgb.baseColorA }, baseColorB: { ...cur.rgb.baseColorB } }
        : null;
      p.rgbLayers = cur.rgbLayers.map((l) => ({
        ...l,
        colorA: { ...l.colorA },
        colorB: { ...l.colorB },
      }));
      p.rgbPerKey = cur.rgbPerKey.map((c) => ({ ...c }));
      p.indicators = cur.indicators
        ? {
            ...cur.indicators,
            flags: computeRgbIndicatorsFlags(cur.indicators),
            capsColor: { ...cur.indicators.capsColor },
            fnLayerColors: [
              { ...cur.indicators.fnLayerColors[0] },
              { ...cur.indicators.fnLayerColors[1] },
              { ...cur.indicators.fnLayerColors[2] },
            ],
            groupNavColor: { ...cur.indicators.groupNavColor },
            groupFkeyColor: { ...cur.indicators.groupFkeyColor },
            groupMediaColor: { ...cur.indicators.groupMediaColor },
            groupSysColor: { ...cur.indicators.groupSysColor },
          }
        : null;
      p.keyCal = cur.keyCal ? cur.keyCal.map((c) => ({ ...c })) : null;
      p.switchTypes = cur.switchTypes ? [...cur.switchTypes] : null;
      p.health = cur.health
        ? { ...cur.health, ...(cur.health.ext ? { ext: { ...cur.health.ext } } : {}) }
        : null;
      p.measuredScanHz = cur.measuredScanHz ?? null;
      p.perfConfig = cur.perfConfig
        ? {
            antiTouch: cur.perfConfig.antiTouch,
            hyperTachyon: cur.perfConfig.hyperTachyon,
            tournamentSafe: Boolean(cur.perfConfig.tournamentSafe),
            priorityKeys: [...cur.perfConfig.priorityKeys],
          }
        : null;
    }
  }

  async setOptions(opts: LibhmkOptions): Promise<void> {
    this.profiles[this.customProfile].options = { ...opts };
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async setProfile(profile: number): Promise<void> {
    this.selectProfile(profile);
  }

  async resetProfile(profile: number): Promise<void> {
    const p = Math.max(0, Math.min(LIBHMK_LIMITS.NUM_PROFILES - 1, profile));
    const fresh = buildDemoProfileStatus(p);
    // Keep global options / RGB / cal synced
    fresh.options = { ...this.profiles[this.customProfile].options };
    fresh.keyCal = this.profiles[this.customProfile].keyCal
      ? this.profiles[this.customProfile].keyCal!.map((c) => ({ ...c }))
      : null;
    fresh.switchTypes = this.profiles[this.customProfile].switchTypes
      ? [...this.profiles[this.customProfile].switchTypes!]
      : null;
    fresh.health = this.profiles[this.customProfile].health
      ? {
          ...this.profiles[this.customProfile].health!,
          ...(this.profiles[this.customProfile].health!.ext
            ? { ext: { ...this.profiles[this.customProfile].health!.ext! } }
            : {}),
        }
      : null;
    fresh.measuredScanHz = this.profiles[this.customProfile].measuredScanHz ?? null;
    fresh.perfConfig = this.profiles[this.customProfile].perfConfig
      ? {
          antiTouch: this.profiles[this.customProfile].perfConfig!.antiTouch,
          hyperTachyon: this.profiles[this.customProfile].perfConfig!.hyperTachyon,
          tournamentSafe: Boolean(this.profiles[this.customProfile].perfConfig!.tournamentSafe),
          priorityKeys: [...this.profiles[this.customProfile].perfConfig!.priorityKeys],
        }
      : null;
    this.profiles[p] = fresh;
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async duplicateProfile(dst: number, src: number): Promise<void> {
    if (
      dst < 0 ||
      dst >= LIBHMK_LIMITS.NUM_PROFILES ||
      src < 0 ||
      src >= LIBHMK_LIMITS.NUM_PROFILES
    ) {
      throw new Error(`Invalid profile index dst=${dst} src=${src}`);
    }
    const copy = cloneLibhmkStatus(this.profiles[src]);
    copy.profile = dst;
    this.profiles[dst] = copy;
    this.emitState();
  }

  async setKeymapRange(
    profile: number,
    layer: number,
    offset: number,
    slice: readonly number[],
  ): Promise<void> {
    const p = this.profiles[profile];
    if (!p || !p.keymaps[layer]) return;
    for (let i = 0; i < slice.length; i++) {
      p.keymaps[layer][offset + i] = slice[i] & 0xff;
    }
    this.emitState();
  }

  async setActuationRange(
    profile: number,
    offset: number,
    slice: readonly LibhmkActuation[],
  ): Promise<void> {
    const p = this.profiles[profile];
    if (!p) return;
    for (let i = 0; i < slice.length; i++) {
      p.actuation[offset + i] = { ...slice[i] };
      if (p.actuationHd) {
        p.actuationHd[offset + i] = actuationHdFromLegacy(slice[i], 3.5);
      }
    }
    this.emitState();
  }

  async setActuationHdRange(
    profile: number,
    offset: number,
    slice: readonly LibhmkActuationHd[],
  ): Promise<void> {
    const p = this.profiles[profile];
    if (!p) return;
    if (!p.actuationHd) {
      p.actuationHd = p.actuation.map((a) => actuationHdFromLegacy(a, 3.5));
    }
    for (let i = 0; i < slice.length; i++) {
      p.actuationHd[offset + i] = { ...slice[i] };
      p.actuation[offset + i] = actuationHdToLegacy(slice[i], 3.5);
    }
    this.emitState();
  }

  async setAdvancedKeysRange(
    profile: number,
    startSlot: number,
    slots: readonly LibhmkAdvancedKey[],
  ): Promise<void> {
    const p = this.profiles[profile];
    if (!p) return;
    for (let i = 0; i < slots.length; i++) {
      validateAdvancedKeySpBoot(slots[i]);
      p.advancedKeys[startSlot + i] = cloneAdvancedKey(slots[i]);
    }
    this.emitState();
  }

  async setMacrosRange(
    profile: number,
    startNode: number,
    nodes: readonly LibhmkMacroNode[],
  ): Promise<void> {
    const p = this.profiles[profile];
    if (!p) return;
    for (let i = 0; i < nodes.length; i++) {
      validateMacroNodeSpBoot(nodes[i]);
      p.macros[startNode + i] = { ...nodes[i] };
    }
    this.emitState();
  }

  async setGamepadButtonsRange(
    profile: number,
    offset: number,
    slice: readonly number[],
  ): Promise<void> {
    const p = this.profiles[profile];
    if (!p) return;
    for (let i = 0; i < slice.length; i++) {
      p.gamepadButtons[offset + i] = slice[i] & 0xff;
    }
    this.emitState();
  }

  async setGamepadOptions(profile: number, opts: LibhmkGamepadOptions): Promise<void> {
    const p = this.profiles[profile];
    if (!p) return;
    p.gamepadOptions = {
      ...opts,
      analogCurve: opts.analogCurve.map(([x, y]) => [x, y]) as LibhmkGamepadOptions['analogCurve'],
    };
    this.emitState();
  }

  async setRgbState(st: LibhmkRgbGlobalState): Promise<void> {
    this.profiles[this.customProfile].rgb = {
      ...st,
      baseColorA: { ...st.baseColorA },
      baseColorB: { ...st.baseColorB },
    };
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async setRgbLayer(idx: number, layer: LibhmkRgbLayer): Promise<void> {
    const cur = this.profiles[this.customProfile];
    if (idx < 0 || idx >= cur.rgbLayers.length) return;
    cur.rgbLayers[idx] = {
      ...layer,
      colorA: { ...layer.colorA },
      colorB: { ...layer.colorB },
    };
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async setRgbPerKeyRange(offset: number, colors: readonly RgbColor[]): Promise<void> {
    const cur = this.profiles[this.customProfile];
    for (let i = 0; i < colors.length; i++) {
      if (offset + i < cur.rgbPerKey.length) {
        cur.rgbPerKey[offset + i] = { ...colors[i] };
      }
    }
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async setRgbIndicators(ind: LibhmkRgbIndicators): Promise<void> {
    this.profiles[this.customProfile].indicators = {
      ...ind,
      flags: computeRgbIndicatorsFlags(ind),
      capsColor: { ...ind.capsColor },
      fnLayerColors: [
        { ...ind.fnLayerColors[0] },
        { ...ind.fnLayerColors[1] },
        { ...ind.fnLayerColors[2] },
      ],
      groupNavColor: { ...ind.groupNavColor },
      groupFkeyColor: { ...ind.groupFkeyColor },
      groupMediaColor: { ...ind.groupMediaColor },
      groupSysColor: { ...ind.groupSysColor },
    };
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async getSwitchTypes(): Promise<number[] | null> {
    const cur = this.profiles[this.customProfile].switchTypes;
    return cur ? [...cur] : null;
  }

  async setSwitchTypes(types: readonly number[]): Promise<void> {
    if (types.length !== LIBHMK_LIMITS.NUM_KEYS) {
      throw new Error(`switch_types length ${types.length} invalid (expected ${LIBHMK_LIMITS.NUM_KEYS})`);
    }
    this.profiles[this.customProfile].switchTypes = types.map(sanitizeSwitchType);
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  async getPerfConfig(): Promise<LibhmkPerfConfig | null> {
    const cur = this.profiles[this.customProfile].perfConfig;
    return cur
      ? {
          antiTouch: cur.antiTouch,
          hyperTachyon: cur.hyperTachyon,
          tournamentSafe: Boolean(cur.tournamentSafe),
          priorityKeys: [...cur.priorityKeys],
        }
      : null;
  }

  async setPerfConfig(cfg: LibhmkPerfConfig): Promise<void> {
    const cleanKeys = sanitizePriorityKeys(cfg.priorityKeys, true);
    const tourney = Boolean(cfg.tournamentSafe);
    this.profiles[this.customProfile].perfConfig = {
      antiTouch: Boolean(cfg.antiTouch),
      hyperTachyon: Boolean(cfg.hyperTachyon),
      tournamentSafe: tourney,
      priorityKeys: cleanKeys,
    };
    const h = this.profiles[this.customProfile].health;
    if (h?.ext) {
      h.ext.activePrioMuxes = cfg.hyperTachyon ? countPriorityMuxes(cleanKeys) : 0;
      if (tourney) {
        h.ext.fwFeatureFlags |= HEALTH_FEAT_FLAGS.TOURNAMENT_ACTIVE;
      } else {
        h.ext.fwFeatureFlags &= ~HEALTH_FEAT_FLAGS.TOURNAMENT_ACTIVE;
      }
    }
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  /** Simulates `0xEE` (`CMD_GET_HEALTH`) single-shot telemetry read in Demo Mode. */
  async getHealth(): Promise<BoardHealth | null> {
    const cur = this.profiles[this.customProfile].health;
    return cur ? { ...cur, ...(cur.ext ? { ext: { ...cur.ext } } : {}) } : null;
  }

  /** Simulates `0xEE` 2-sample Board Health & live scan Hz measurement in Demo Mode. */
  async measureHealth(windowMs = 200): Promise<BoardHealthMeasurement> {
    const clampedMs = Math.max(50, Math.min(2000, Math.round(windowMs)));
    await new Promise<void>((resolve) => setTimeout(resolve, Math.min(clampedMs, 180)));
    this.demoHealthTick += 1;
    const curProfile = this.profiles[this.customProfile];
    const prev = curProfile.health ?? makeDefaultDemoHealth();
    const perf = curProfile.perfConfig;
    const tempOffset = [0, 1, 2, 1, 0, -1][this.demoHealthTick % 6];
    const mvOffset = [0, -2, 2, 4, -3, 1][this.demoHealthTick % 6];
    const hzOffset = [0, 4, -3, 6, -5, 2][this.demoHealthTick % 6];
    const scanHz = 5245 + hzOffset;
    const activeMuxes = perf?.hyperTachyon ? countPriorityMuxes(perf.priorityKeys) : 0;
    const nextExt = makeDefaultDemoHealthExt(activeMuxes, Boolean(perf?.tournamentSafe));
    nextExt.scanToUsbUs = 18 + (this.demoHealthTick % 3);
    nextExt.sofJitterUsX10 = 5 + (this.demoHealthTick % 3);
    nextExt.minVddaMv = Math.min(prev.ext?.minVddaMv ?? 3294, 3308 + mvOffset);
    nextExt.wlEraseCount = prev.ext?.wlEraseCount ?? 42;
    const nextHealth: BoardHealth = {
      vddaMv: 3308 + mvOffset,
      pb0Adc: 2485,
      pa4Adc: 3054,
      tempDeciC: 358 + tempOffset,
      sysclkMhz: 168,
      brownoutActive: false,
      fwMinor: 15,
      frameSeq: (prev.frameSeq + Math.round(scanHz * (clampedMs / 1000))) >>> 0,
      ext: nextExt,
    };
    curProfile.health = nextHealth;
    curProfile.measuredScanHz = scanHz;
    this.syncGlobalAcrossProfiles();
    this.emitState();
    return { health: { ...nextHealth, ext: { ...nextExt } }, scanHz };
  }

  async applyRgbPreset(presetId: number): Promise<void> {
    const cur = this.profiles[this.customProfile];
    const preset = rgbPresetConfig(presetId, cur.rgb?.brightnessUnlock ?? false);
    if (!preset) return;
    cur.rgb = preset.rgb;
    cur.rgbLayers = preset.layers;
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  /** Simulates `CMD_RECALIBRATE (0x04)` resting baseline resample. */
  async recalibrate(): Promise<void> {
    const cal = this.profiles[this.customProfile].keyCal;
    if (cal) {
      for (const c of cal) {
        c.liveSpan = Math.max(1150, c.savedSpan || 1220);
        c.isUnsavedExpansion = false;
        c.needsCalibration = !c.isSaved;
      }
    }
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  /** Simulates `CMD_RESET_KEY_CALIBRATION (0xE8)` for guided key calibration testing. */
  async resetKeyCalibration(keys: readonly number[]): Promise<boolean> {
    const cal = this.profiles[this.customProfile].keyCal;
    if (cal) {
      for (const k of keys) {
        if (k >= 0 && k < cal.length) {
          cal[k] = {
            liveSpan: 400,
            savedSpan: 0,
            isSaved: false,
            isUnsavedExpansion: false,
            needsCalibration: true,
          };
        }
      }
    }
    this.syncGlobalAcrossProfiles();
    this.emitState();
    return true;
  }

  /** Simulates `CMD_SAVE_CALIBRATION_THRESHOLD (0x0F)` persisting learned spans. */
  async saveCalibrationThreshold(): Promise<void> {
    const cal = this.profiles[this.customProfile].keyCal;
    if (cal) {
      for (const c of cal) {
        if (c.liveSpan >= 900) {
          c.savedSpan = c.liveSpan;
          c.isSaved = true;
          c.isUnsavedExpansion = false;
          c.needsCalibration = false;
        }
      }
    }
    this.syncGlobalAcrossProfiles();
    this.emitState();
  }

  /** Exports all 4 in-memory demo profiles as a valid `LibhmkBackup` JSON object. */
  readFullBackup(localPrefs?: StudioLocalPrefs | null): LibhmkBackup {
    return buildLibhmkBackupFromProfiles(this.profiles, this.customProfile, { localPrefs });
  }

  /** Validates and restores all 4 profiles in-memory from a `LibhmkBackup`. */
  restoreFullBackup(input: LibhmkBackup | string): LibhmkStatus {
    const res = parseAndValidateLibhmkBackup(input);
    if (!res.ok || !res.backup) {
      throw new Error(`Invalid backup: ${res.errors.join('; ')}`);
    }
    const b = res.backup;
    const restoredSwitchTypes =
      Array.isArray(b.switch_types) && b.switch_types.length === LIBHMK_LIMITS.NUM_KEYS
        ? b.switch_types.map(sanitizeSwitchType)
        : null;
    for (let p = 0; p < LIBHMK_LIMITS.NUM_PROFILES; p++) {
      const next = backupProfileToStatus(b, p, this.profiles[p]);
      if (restoredSwitchTypes) {
        next.switchTypes = [...restoredSwitchTypes];
      }
      this.profiles[p] = next;
    }
    this.customProfile = b.active_profile;
    this.syncGlobalAcrossProfiles();
    this.emitState();
    return this.getStatus();
  }

  private startPhysicsTimer(): void {
    if (this.loopTimer !== null || !this.started || this.mode !== 'custom') return;
    this.loopTimer = setInterval(() => {
      if (this.mode !== 'custom') {
        this.stopPhysicsTimer();
        return;
      }
      this.stepPhysics();
      this.emitDepthFrame();
    }, this.intervalMs);
  }

  private stopPhysicsTimer(): void {
    if (this.loopTimer !== null) {
      clearInterval(this.loopTimer);
      this.loopTimer = null;
    }
  }

  switchMode(mode: ConnectableMode): void {
    if (this.mode === mode) return;
    this.mode = mode;
    this.targetDepthMm.fill(0);
    this.currentDepthMm.fill(0);
    if (mode === 'custom') {
      this.startPhysicsTimer();
    } else {
      this.stopPhysicsTimer();
    }
    this.emitState();
    this.emitDepthFrame();
  }

  selectProfile(profileIndex: number): void {
    const clamped = Math.max(0, Math.min(LIBHMK_LIMITS.NUM_PROFILES - 1, profileIndex));
    if (this.customProfile === clamped) return;
    this.customProfile = clamped;
    this.emitState();
  }

  /** Set pressed state for an on-screen key index (`0..60`). */
  setKeyPressed(keyIndex: number, pressed: boolean, peakMm = 3.5): void {
    if (keyIndex < 0 || keyIndex >= LIBHMK_LIMITS.NUM_KEYS) return;
    this.targetDepthMm[keyIndex] = pressed ? Math.max(0, Math.min(4.0, peakMm)) : 0;
  }

  /** Set a specific target travel depth in millimeters (`0..4.0`) for a key. */
  setKeyDepthMm(keyIndex: number, mm: number): void {
    if (keyIndex < 0 || keyIndex >= LIBHMK_LIMITS.NUM_KEYS) return;
    this.targetDepthMm[keyIndex] = Math.max(0, Math.min(4.0, mm));
  }

  /** Trigger a key press/release from a browser `KeyboardEvent.code` string. */
  setKeyPressedByCode(code: string, pressed: boolean): number | null {
    const idx = DOM_CODE_TO_KEY_INDEX[code];
    if (idx === undefined) return null;
    this.setKeyPressed(idx, pressed);
    return idx;
  }

  /** Release all simulated held keys. */
  releaseAllKeys(): void {
    this.targetDepthMm.fill(0);
  }

  /** Returns the current 61-key analog sample frame immediately (with v2.15 1 um `distanceUm`). */
  getAnalogSnapshot(travelMm = 3.5): AnalogKeySample[] {
    const samples: AnalogKeySample[] = new Array(LIBHMK_LIMITS.NUM_KEYS);
    for (let i = 0; i < LIBHMK_LIMITS.NUM_KEYS; i++) {
      const mm = Math.min(travelMm, Math.max(0, this.currentDepthMm[i]));
      const distanceUm = Math.round(mm * 1000);
      const distance = mmToDistFor(mm, travelMm);
      // Realistic Hall sensor curve: resting ~2100 ADC, bottomed ~880 ADC
      const adc = Math.round(2100 - (distance / 255) * 1220);
      samples[i] = {
        keyIndex: i,
        adc,
        distance,
        mm: distanceUm / 1000,
        distanceUm,
      };
    }
    return samples;
  }

  /** Starts the 60 Hz depth physics loop and optionally binds `window` keydown/keyup listeners. */
  start(options: { attachKeyboard?: boolean; intervalMs?: number } = {}): void {
    this.started = true;
    this.intervalMs = options.intervalMs ?? 16;
    if (this.mode === 'custom') {
      this.startPhysicsTimer();
    }
    if (options.attachKeyboard !== false && this.detachKeyboard === null && typeof window !== 'undefined') {
      const onKeyDown = (e: KeyboardEvent) => {
        if (this.mode !== 'custom' || this.isTypingInInput(e.target)) return;
        this.setKeyPressedByCode(e.code, true);
      };
      const onKeyUp = (e: KeyboardEvent) => {
        if (this.mode !== 'custom') return;
        this.setKeyPressedByCode(e.code, false);
      };
      const onBlur = () => {
        this.releaseAllKeys();
      };
      window.addEventListener('keydown', onKeyDown);
      window.addEventListener('keyup', onKeyUp);
      window.addEventListener('blur', onBlur);
      this.detachKeyboard = () => {
        window.removeEventListener('keydown', onKeyDown);
        window.removeEventListener('keyup', onKeyUp);
        window.removeEventListener('blur', onBlur);
      };
    }
  }

  stop(): void {
    this.started = false;
    this.stopPhysicsTimer();
    if (this.detachKeyboard !== null) {
      this.detachKeyboard();
      this.detachKeyboard = null;
    }
  }

  dispose(): void {
    this.stop();
    this.stateListeners.clear();
    this.depthListeners.clear();
  }

  subscribeState(listener: DemoStateListener): () => void {
    this.stateListeners.add(listener);
    listener(this.getState());
    return () => {
      this.stateListeners.delete(listener);
    };
  }

  subscribeDepth(listener: DemoDepthListener): () => void {
    this.depthListeners.add(listener);
    listener(this.getAnalogSnapshot());
    return () => {
      this.depthListeners.delete(listener);
    };
  }

  private stepPhysics(): void {
    let calUpdated = false;
    const cal = this.profiles[this.customProfile]?.keyCal;
    for (let i = 0; i < LIBHMK_LIMITS.NUM_KEYS; i++) {
      const target = this.targetDepthMm[i];
      const cur = this.currentDepthMm[i];
      const diff = target - cur;
      if (Math.abs(diff) < 0.02) {
        this.currentDepthMm[i] = target;
      } else {
        // Snappy Hall-effect travel response (~45% convergence per 16 ms frame)
        this.currentDepthMm[i] = cur + diff * 0.45;
      }
      // During simulated guided calibration, bottoming out a reset key learns its span
      if (cal && !cal[i].isSaved && this.currentDepthMm[i] >= 3.0 && cal[i].liveSpan < 1200) {
        cal[i].liveSpan = 1230 + ((i * 11) % 45);
        calUpdated = true;
      }
    }
    if (calUpdated) {
      this.syncGlobalAcrossProfiles();
      this.emitState();
    }
  }

  private emitState(): void {
    const snap = this.getState();
    for (const listener of this.stateListeners) {
      listener(snap);
    }
  }

  private emitDepthFrame(): void {
    if (this.depthListeners.size === 0) return;
    const snap = this.getAnalogSnapshot();
    for (const listener of this.depthListeners) {
      listener(snap);
    }
  }

  private isTypingInInput(target: EventTarget | null): boolean {
    if (!target || typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) {
      return false;
    }
    const tag = target.tagName;
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
  }
}
