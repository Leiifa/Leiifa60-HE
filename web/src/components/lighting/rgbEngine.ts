/**
 * Stage 4 Layered RGB Engine + v2.09 Caps Lock & Fn Smart Indicators
 * preview evaluator for Leiifa60 HE Web.
 *
 * Mirrors:
 * - `d:\Madlions\firmware\libhmk\src\rgb_engine.c`
 * - `d:\Madlions\src\libhmk.rs` (`rgb_preset_config`, `RGB_PRESETS`, `RGB_IND_*`)
 * - `d:\Madlions\src\bin\leiifa60-he\keyboard.rs` (`apply_indicator_preview`)
 * - `d:\Madlions\src\bin\leiifa60-he\libhmk_ui.rs` (`STUDIO_SWATCHES`)
 */

import { KEYS_61, KEY_COUNT } from '@/layout/keys61';
import type {
  LibhmkAdvancedKey,
  LibhmkRgbGlobalState,
  LibhmkRgbIndicators,
  LibhmkRgbLayer,
  RgbColor,
} from '@/hid/libhmk';
import { LIBHMK_LIMITS } from '@/hid/constants';

export type RgbTriple = readonly [number, number, number];

export type IndicatorPreviewMode =
  | { kind: 'off' }
  | { kind: 'caps' }
  | { kind: 'fn'; layer: 1 | 2 | 3 };

export interface RgbPresetMeta {
  readonly id: number;
  readonly shortName: string;
  readonly name: string;
  readonly description: string;
}

export const RGB_PRESETS: readonly RgbPresetMeta[] = [
  {
    id: 0,
    shortName: 'Leiifa Amber',
    name: 'Leiifa Amber + RT Glow',
    description:
      'Warm amber base that brightens to white as you press each magnetic key.',
  },
  {
    id: 1,
    shortName: 'Deep Teal RT',
    name: 'Deep Teal + RT Glow',
    description:
      'Teal base with cyan-to-gold Rapid Trigger travel glow.',
  },
  {
    id: 2,
    shortName: 'Spectrum Spark',
    name: 'Spectrum Wave + RT Spark',
    description:
      '60 FPS rainbow wave layered with white live-press highlights.',
  },
  {
    id: 3,
    shortName: 'Stealth Touch',
    name: 'Touch Only (Stealth RT)',
    description:
      'All keys stay dark until touched, then light blue-to-magenta by press depth.',
  },
  {
    id: 4,
    shortName: 'Synthwave Ripple',
    name: 'Synthwave Sunset + Ripple',
    description:
      'Pink-to-cyan gradient with gold ripples on every keypress.',
  },
  {
    id: 5,
    shortName: 'Breathing Ember',
    name: 'Breathing Ember + Gold Trail',
    description:
      'Slow ember breathing layered with golden reactive trails.',
  },
  {
    id: 6,
    shortName: 'Tachyon Esports',
    name: 'Tachyon Esports',
    description:
      'Static amber-white lighting with Tachyon Mode on and animated LED updates paused.',
  },
  {
    id: 7,
    shortName: 'Lights Out',
    name: 'Lights Out (Tachyon)',
    description:
      'All LEDs off with Tachyon Mode on for lowest power draw.',
  },
] as const;

export const RGB_BLEND_MODES = [
  { id: 0, name: 'Alpha' },
  { id: 1, name: 'Add' },
  { id: 2, name: 'Screen' },
  { id: 3, name: 'Override' },
] as const;

export const RGB_DIRS = [
  { id: 0, name: 'Left to right', short: 'L to R' },
  { id: 1, name: 'Right to left', short: 'R to L' },
  { id: 2, name: 'Top to bottom', short: 'T to B' },
  { id: 3, name: 'Bottom to top', short: 'B to T' },
  { id: 4, name: 'Radial', short: 'Radial' },
] as const;

/** Exact 2x6 quick colour swatches from `libhmk_ui.rs` (`STUDIO_SWATCHES`). */
export const STUDIO_SWATCHES: readonly RgbColor[] = [
  { r: 0x00, g: 0x00, b: 0x00 },
  { r: 0x3c, g: 0x7e, b: 0xff },
  { r: 0x00, g: 0xe6, b: 0x76 },
  { r: 0x00, g: 0xff, b: 0xcc },
  { r: 0xff, g: 0xc4, b: 0x00 },
  { r: 0xff, g: 0x38, b: 0x00 },
  { r: 0xff, g: 0x1e, b: 0x8e },
  { r: 0x9b, g: 0x51, b: 0xe0 },
  { r: 0x00, g: 0xc0, b: 0xff },
  { r: 0x08, g: 0x60, b: 0x70 },
  { r: 0x90, g: 0x5c, b: 0x00 },
  { r: 0xff, g: 0xff, b: 0xff },
];

export function rgbFromHexNumber(hex: number): RgbColor {
  return {
    r: (hex >> 16) & 0xff,
    g: (hex >> 8) & 0xff,
    b: hex & 0xff,
  };
}

export function rgbToHex(c: RgbColor): string {
  const to2 = (v: number) =>
    Math.max(0, Math.min(255, Math.round(v)))
      .toString(16)
      .padStart(2, '0')
      .toUpperCase();
  return `#${to2(c.r)}${to2(c.g)}${to2(c.b)}`;
}

export function hexToRgb(input: string): RgbColor | null {
  const clean = input.trim().replace(/^#/, '');
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  return {
    r: Number.parseInt(clean.slice(0, 2), 16),
    g: Number.parseInt(clean.slice(2, 4), 16),
    b: Number.parseInt(clean.slice(4, 6), 16),
  };
}

export function rgbEqual(a: RgbColor, b: RgbColor): boolean {
  return a.r === b.r && a.g === b.g && a.b === b.b;
}

/** Convert RGB (0..255) -> HSV (h: 0..360, s: 0..1, v: 0..1). */
export function rgbToHsv(c: RgbColor): { h: number; s: number; v: number } {
  const r = c.r / 255;
  const g = c.g / 255;
  const b = c.b / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d >= 1e-6) {
    if (Math.abs(max - r) < 1e-6) {
      h = 60 * (((g - b) / d + 6) % 6);
    } else if (Math.abs(max - g) < 1e-6) {
      h = 60 * ((b - r) / d + 2);
    } else {
      h = 60 * ((r - g) / d + 4);
    }
  }
  const s = max < 1e-6 ? 0 : d / max;
  return {
    h: ((h % 360) + 360) % 360,
    s: Math.max(0, Math.min(1, s)),
    v: Math.max(0, Math.min(1, max)),
  };
}

/** Convert HSV (h: 0..360, s: 0..1, v: 0..1) -> RGB (0..255). */
export function hsvToRgb(hIn: number, sIn: number, vIn: number): RgbColor {
  const h = ((hIn % 360) + 360) % 360;
  const s = Math.max(0, Math.min(1, sIn));
  const v = Math.max(0, Math.min(1, vIn));
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  let r = 0;
  let g = 0;
  let b = 0;
  const sector = Math.floor(h / 60);
  if (sector === 0) [r, g, b] = [c, x, 0];
  else if (sector === 1) [r, g, b] = [x, c, 0];
  else if (sector === 2) [r, g, b] = [0, c, x];
  else if (sector === 3) [r, g, b] = [0, x, c];
  else if (sector === 4) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];

  return {
    r: Math.max(0, Math.min(255, Math.round((r + m) * 255))),
    g: Math.max(0, Math.min(255, Math.round((g + m) * 255))),
    b: Math.max(0, Math.min(255, Math.round((b + m) * 255))),
  };
}

/**
 * Exact mirror of `rgb_preset_config()` in `src/libhmk.rs` & `rgb_apply_preset()`
 * in `rgb_engine.c` so presets can be staged cleanly in the draft, previewed live,
 * undone/redone, and written only when saved.
 */
export function buildRgbPresetConfig(
  presetId: number,
  brightnessUnlock: boolean,
): { state: LibhmkRgbGlobalState; layers: LibhmkRgbLayer[] } | null {
  const emptyLayer = (): LibhmkRgbLayer => ({
    fxType: 0,
    blend: 0,
    dir: 0,
    speed: 0,
    width: 0,
    opacity: 0,
    colorA: { r: 0, g: 0, b: 0 },
    colorB: { r: 0, g: 0, b: 0 },
  });
  const fx = (
    fxType: number,
    blend: number,
    dir: number,
    speed: number,
    width: number,
    opacity: number,
    aHex: number,
    bHex: number,
  ): LibhmkRgbLayer => ({
    fxType,
    blend,
    dir,
    speed,
    width,
    opacity,
    colorA: rgbFromHexNumber(aHex),
    colorB: rgbFromHexNumber(bHex),
  });

  const state: LibhmkRgbGlobalState = {
    brightness: 166,
    brightnessUnlock,
    tachyonMode: false,
    presetId,
    baseMode: 1,
    baseDir: 0,
    baseColorA: { r: 0, g: 0, b: 0 },
    baseColorB: { r: 0, g: 0, b: 0 },
  };
  const layers: LibhmkRgbLayer[] = [
    emptyLayer(),
    emptyLayer(),
    emptyLayer(),
    emptyLayer(),
  ];

  const solid = (hex: number) => {
    const c = rgbFromHexNumber(hex);
    state.baseColorA = c;
    state.baseColorB = { ...c };
  };

  switch (presetId) {
    case 0:
      solid(0x905c00);
      layers[0] = fx(6, 0, 0, 128, 128, 255, 0xffc400, 0xffffff);
      break;
    case 1:
      solid(0x086070);
      layers[0] = fx(6, 0, 0, 128, 128, 255, 0x00ffcc, 0xffd000);
      break;
    case 2:
      state.baseMode = 0;
      layers[0] = fx(1, 3, 0, 96, 200, 220, 0, 0);
      layers[1] = fx(6, 1, 0, 128, 128, 255, 0x808080, 0xffffff);
      break;
    case 3:
      state.brightness = 178;
      state.baseMode = 0;
      layers[0] = fx(6, 3, 0, 128, 128, 255, 0x00c0ff, 0xff20b0);
      break;
    case 4:
      state.baseMode = 2;
      state.baseColorA = rgbFromHexNumber(0xff1e8e);
      state.baseColorB = rgbFromHexNumber(0x00d4ff);
      layers[0] = fx(5, 1, 4, 144, 36, 255, 0xffe040, 0x401060);
      break;
    case 5:
      solid(0x550808);
      layers[0] = fx(3, 0, 0, 48, 128, 180, 0xff3800, 0x700a0a);
      layers[1] = fx(4, 1, 0, 128, 128, 255, 0xffd040, 0x902000);
      break;
    case 6:
      state.brightness = 140;
      state.tachyonMode = true;
      solid(0xffb820);
      break;
    case 7:
      state.brightness = 0;
      state.tachyonMode = true;
      state.baseMode = 0;
      break;
    default:
      return null;
  }

  return { state, layers };
}

// ---------------------------------------------------------------------------
// Real-time 60 FPS animated RGB evaluation matching firmware `rgb_engine.c`
// ---------------------------------------------------------------------------

/** Precomputed radial coordinates 0..255 matching `radial_coord[61]` in `rgb_engine.c`. */
const RADIAL_COORD: readonly number[] = [
  251, 223, 196, 170, 151, 135, 125, 125, 135, 151, 170, 196, 223, 251, 227,
  196, 164, 133, 103, 80, 64, 64, 80, 103, 133, 164, 196, 227, 219, 186, 153,
  117, 84, 51, 17, 17, 51, 84, 117, 153, 219, 196, 133, 103, 80, 64, 64, 80,
  103, 133, 164, 196, 227, 251, 223, 196, 125, 151, 170, 196, 223,
];

/** Precomputed physical LED coordinates matching `rgb_led_hw_map[i].x` (0..224) & `.y` (0..64). */
const LED_COORDS: readonly { x: number; y: number }[] = KEYS_61.map((k) => {
  const cx = k.x + k.width * 0.5;
  const cy = k.y + 0.5;
  return {
    x: Math.max(0, Math.min(224, Math.round((cx / 15) * 224))),
    y: Math.max(0, Math.min(64, Math.round((cy / 5) * 64))),
  };
});

function scale8(a: number, b: number): number {
  return Math.floor((a * b + 127) / 255);
}

function lerp8(a: number, b: number, t: number): number {
  return Math.max(0, Math.min(255, Math.floor(a + ((b - a) * t) / 255)));
}

function lerpColor(a: RgbColor, b: RgbColor, t: number): RgbColor {
  return {
    r: lerp8(a.r, b.r, t),
    g: lerp8(a.g, b.g, t),
    b: lerp8(a.b, b.b, t),
  };
}

/** Exact integer triangle-smoothed sine approximation from `rgb_engine.c`. */
function sin8Approx(x: number): number {
  const xm = x & 0xff;
  const tri = xm < 128 ? xm * 2 : (255 - xm) * 2;
  const t2 = Math.floor((tri * tri) / 255);
  const res = Math.floor((t2 * (3 * 255 - 2 * tri)) / (255 * 255));
  return res > 255 ? 255 : res;
}

/** Exact integer hue wheel from `rgb_engine.c` (`h` in `0..255`). */
function hueToRgb8(hIn: number): RgbColor {
  const h = ((hIn % 256) + 256) & 0xff;
  const region = Math.floor(h / 43);
  const rem = ((h - region * 43) * 6) & 0xff;
  switch (region) {
    case 0:
      return { r: 255, g: rem, b: 0 };
    case 1:
      return { r: 255 - rem, g: 255, b: 0 };
    case 2:
      return { r: 0, g: 255, b: rem };
    case 3:
      return { r: 0, g: 255 - rem, b: 255 };
    case 4:
      return { r: rem, g: 0, b: 255 };
    default:
      return { r: 255, g: 0, b: 255 - rem };
  }
}

function ledDirCoord(ledIdx: number, dir: number): number {
  const m = LED_COORDS[ledIdx] ?? { x: 0, y: 0 };
  switch (dir) {
    case 1:
      return 255 - Math.floor((m.x * 255) / 224);
    case 2:
      return Math.floor((m.y * 255) / 64);
    case 3:
      return 255 - Math.floor((m.y * 255) / 64);
    case 4:
      return RADIAL_COORD[ledIdx] ?? 0;
    default:
      return Math.floor((m.x * 255) / 224);
  }
}

function blendPixel(
  dst: RgbColor,
  src: RgbColor,
  alpha: number,
  mode: number,
): RgbColor {
  if (alpha <= 0) return dst;
  switch (mode) {
    case 1: // Add
      return {
        r: Math.min(255, dst.r + scale8(src.r, alpha)),
        g: Math.min(255, dst.g + scale8(src.g, alpha)),
        b: Math.min(255, dst.b + scale8(src.b, alpha)),
      };
    case 2: {
      // Screen
      const sr = scale8(src.r, alpha);
      const sg = scale8(src.g, alpha);
      const sb = scale8(src.b, alpha);
      return {
        r: 255 - scale8(255 - dst.r, 255 - sr),
        g: 255 - scale8(255 - dst.g, 255 - sg),
        b: 255 - scale8(255 - dst.b, 255 - sb),
      };
    }
    case 3: // Override
      return {
        r: scale8(src.r, alpha),
        g: scale8(src.g, alpha),
        b: scale8(src.b, alpha),
      };
    default: // Alpha
      return lerpColor(dst, src, alpha);
  }
}

interface RippleSlot {
  x: number;
  y: number;
  startMs: number;
  active: boolean;
}

export interface RgbRuntimeState {
  reactiveLevels: Uint8Array;
  prevPressed: Uint8Array;
  ripples: RippleSlot[];
  nextRippleSlot: number;
  animPhase: number;
  lastFrameMs: number;
}

export function createRgbRuntimeState(): RgbRuntimeState {
  return {
    reactiveLevels: new Uint8Array(KEY_COUNT),
    prevPressed: new Uint8Array(KEY_COUNT),
    ripples: Array.from({ length: 4 }, () => ({
      x: 0,
      y: 0,
      startMs: 0,
      active: false,
    })),
    nextRippleSlot: 0,
    animPhase: 0,
    lastFrameMs: 0,
  };
}

export function triggerPreviewRipple(
  runtime: RgbRuntimeState,
  keyIdx: number,
  nowMs: number,
): void {
  if (keyIdx < 0 || keyIdx >= KEY_COUNT) return;
  runtime.reactiveLevels[keyIdx] = 255;
  const c = LED_COORDS[keyIdx];
  runtime.ripples[runtime.nextRippleSlot] = {
    x: c.x,
    y: c.y,
    startMs: nowMs,
    active: true,
  };
  runtime.nextRippleSlot = (runtime.nextRippleSlot + 1) % 4;
}

/** True when a key has an explicit non-transparent mapping or advanced key on `layer`. */
export function isFnKeyMapped(
  keymaps: readonly (readonly number[])[],
  advancedKeys: readonly LibhmkAdvancedKey[],
  layer: number,
  keyIdx: number,
): boolean {
  const kc = keymaps[layer]?.[keyIdx] ?? 0;
  if (kc !== 0x00 && kc !== 0x01 && kc !== 0xd4) return true;
  return advancedKeys.some(
    (ak) =>
      ak.data.kind !== 'none' &&
      ak.layer === layer &&
      (ak.key === keyIdx ||
        (ak.data.kind === 'null_bind' && ak.data.secondaryKey === keyIdx)),
  );
}

function classifyFnKeyColor(
  kc: number,
  ind: LibhmkRgbIndicators,
  fallback: RgbColor,
): RgbColor {
  // Arrows / Nav (`0x44..=0x50`)
  if (kc >= 0x44 && kc <= 0x50) return ind.groupNavColor;
  // Function keys F1..F24 (`0x38..=0x43`, `0x64..=0x6F`)
  if ((kc >= 0x38 && kc <= 0x43) || (kc >= 0x64 && kc <= 0x6f)) {
    return ind.groupFkeyColor;
  }
  // Media / Consumer / System / Mouse (`0x83..=0x9F`)
  if (kc >= 0x83 && kc <= 0x9f) return ind.groupMediaColor;
  // Profiles / Layers / Special (`0xC0..=0xD3`)
  if (kc >= 0xc0 && kc <= 0xd3) return ind.groupSysColor;
  return fallback;
}

export interface RgbEvalInput {
  rgb: LibhmkRgbGlobalState;
  layers: readonly LibhmkRgbLayer[];
  perKey: readonly RgbColor[];
  indicators: LibhmkRgbIndicators | null;
  keymaps: readonly (readonly number[])[];
  advancedKeys: readonly LibhmkAdvancedKey[];
  profile: number;
  depthsMm: readonly number[];
  maxTravelMm?: number;
  /** Optional per-key physical travel in mm (`3.4` / `3.5` / `4.0`) for accurate RT Depth Glow scaling. */
  perKeyTravelMm?: readonly number[];
  indicatorPreview: IndicatorPreviewMode;
  nowMs: number;
}

export interface RgbEvalOutput {
  colors: RgbTriple[];
  brightnessFrac: number;
}

/**
 * Evaluates one 60 FPS frame of the Stage 4 Layered RGB engine + v2.09 Smart Indicators.
 * Mutates `runtime` in-place for smooth reactive fade tails and expanding shockwave ripples.
 */
export function evaluateRgbFrame(
  runtime: RgbRuntimeState,
  input: RgbEvalInput,
): RgbEvalOutput {
  const {
    rgb,
    layers,
    perKey,
    indicators,
    keymaps,
    advancedKeys,
    profile,
    depthsMm,
    maxTravelMm = 4.0,
    perKeyTravelMm,
    indicatorPreview,
    nowMs,
  } = input;

  // Advance phase at ~60 FPS tick cadence matching `rgb_engine.c` (`16 ms` frame interval)
  if (runtime.lastFrameMs === 0) {
    runtime.lastFrameMs = nowMs;
  }
  const dt = Math.max(0, Math.min(100, nowMs - runtime.lastFrameMs));
  runtime.lastFrameMs = nowMs;
  const ticks = dt / 16;
  runtime.animPhase += ticks;

  // Update reactive levels and ripples from live 60 Hz depth telemetry
  const decay = Math.max(1, Math.round(10 * ticks));
  for (let k = 0; k < KEY_COUNT; k++) {
    const depth = depthsMm[k] ?? 0;
    const pressed = depth > 0.25;
    if (pressed) {
      runtime.reactiveLevels[k] = 255;
      if (!runtime.prevPressed[k]) {
        const c = LED_COORDS[k];
        runtime.ripples[runtime.nextRippleSlot] = {
          x: c.x,
          y: c.y,
          startMs: nowMs,
          active: true,
        };
        runtime.nextRippleSlot = (runtime.nextRippleSlot + 1) % 4;
      }
    } else if (runtime.reactiveLevels[k] > 0) {
      runtime.reactiveLevels[k] = Math.max(0, runtime.reactiveLevels[k] - decay);
    }
    runtime.prevPressed[k] = pressed ? 1 : 0;
  }

  for (let r = 0; r < runtime.ripples.length; r++) {
    if (runtime.ripples[r].active && nowMs - runtime.ripples[r].startMs > 1500) {
      runtime.ripples[r].active = false;
    }
  }

  // 1. Base Layer
  const frame: RgbColor[] = new Array<RgbColor>(KEY_COUNT);
  for (let i = 0; i < KEY_COUNT; i++) {
    if (rgb.baseMode === 1) {
      frame[i] = { ...rgb.baseColorA };
    } else if (rgb.baseMode === 2) {
      const coord = ledDirCoord(i, rgb.baseDir);
      frame[i] = lerpColor(rgb.baseColorA, rgb.baseColorB, coord);
    } else if (rgb.baseMode === 3) {
      const pk = perKey[i];
      frame[i] = pk ? { ...pk } : { r: 0, g: 0, b: 0 };
    } else {
      frame[i] = { r: 0, g: 0, b: 0 };
    }
  }

  // 2. Stackable Effect Layers (paused in Real Tachyon Mode!)
  if (!rgb.tachyonMode) {
    for (let li = 0; li < layers.length; li++) {
      const layer = layers[li];
      if (!layer || layer.fxType === 0 || layer.opacity === 0) continue;

      const width = Math.max(1, layer.width);
      const speedStep = Math.floor((layer.speed * runtime.animPhase) / 64);

      let breathSrc: RgbColor = { r: 0, g: 0, b: 0 };
      let breathAlpha = 0;
      if (layer.fxType === 3) {
        const breath = sin8Approx(speedStep & 0xff);
        breathSrc = lerpColor(layer.colorA, layer.colorB, breath);
        breathAlpha = scale8(layer.opacity, breath);
        if (breathAlpha === 0) continue;
      }

      const rippleRadii = [0, 0, 0, 0];
      const rippleBand = Math.max(12, width);
      if (layer.fxType === 5) {
        let anyRipple = false;
        for (let r = 0; r < 4; r++) {
          if (runtime.ripples[r].active) {
            const elapsed = Math.max(0, nowMs - runtime.ripples[r].startMs);
            rippleRadii[r] = Math.floor((elapsed * (layer.speed + 32)) / 512);
            anyRipple = true;
          }
        }
        if (!anyRipple) continue;
      }

      for (let i = 0; i < KEY_COUNT; i++) {
        let src: RgbColor = { r: 0, g: 0, b: 0 };
        let alpha = layer.opacity;

        switch (layer.fxType) {
          case 1: {
            // Rainbow Wave
            const coord = ledDirCoord(i, layer.dir);
            const hue = (Math.floor((coord * 255) / width) - speedStep) & 0xff;
            src = hueToRgb8(hue);
            break;
          }
          case 2: {
            // Dual Color Wave
            const coord = ledDirCoord(i, layer.dir);
            const ph = (Math.floor((coord * 255) / width) - speedStep) & 0xff;
            src = lerpColor(layer.colorA, layer.colorB, sin8Approx(ph));
            break;
          }
          case 3: {
            // Breathing
            src = breathSrc;
            alpha = breathAlpha;
            break;
          }
          case 4: {
            // Reactive Fade
            const lvl = runtime.reactiveLevels[i];
            src = lerpColor(layer.colorB, layer.colorA, lvl);
            alpha = scale8(layer.opacity, lvl);
            break;
          }
          case 5: {
            // Shockwave Ripple
            let peak = 0;
            const c = LED_COORDS[i];
            for (let r = 0; r < 4; r++) {
              const rip = runtime.ripples[r];
              if (!rip.active) continue;
              const radius = rippleRadii[r];
              const adx = Math.abs(c.x - rip.x);
              const ady = Math.abs(c.y - rip.y) * 2;
              const outer = radius + rippleBand;
              if (adx >= outer || ady >= outer) continue;
              const dist = Math.round(Math.hypot(adx, ady));
              const diff = Math.abs(dist - radius);
              if (diff < rippleBand) {
                const intensity = Math.floor(((rippleBand - diff) * 255) / rippleBand);
                if (intensity > peak) peak = intensity;
              }
            }
            src = lerpColor(layer.colorB, layer.colorA, peak);
            alpha = scale8(layer.opacity, peak);
            break;
          }
          case 6: {
            // Live RT Depth Glow (scaled per-key using switchTravelMm)
            const depth = depthsMm[i] ?? 0;
            const travel = Math.max(0.1, perKeyTravelMm?.[i] ?? maxTravelMm);
            const dist = Math.min(255, Math.max(0, Math.round((depth / travel) * 255)));
            if (dist < 10) {
              alpha = 0;
            } else {
              src = lerpColor(layer.colorA, layer.colorB, dist);
              alpha = scale8(layer.opacity, dist);
            }
            break;
          }
          default:
            alpha = 0;
            break;
        }

        frame[i] = blendPixel(frame[i], src, alpha, layer.blend);
      }
    }
  }

  // 2.5. v2.09 Caps Lock & Fn Layer Smart Indicators Overlay
  if (
    indicators &&
    indicatorPreview.kind !== 'off' &&
    (!rgb.tachyonMode || indicators.showInTachyon)
  ) {
    const activeLayer = indicatorPreview.kind === 'fn' ? indicatorPreview.layer : 0;

    if (indicators.fnEnabled && activeLayer >= 1) {
      const layerColor =
        indicators.fnLayerColors[Math.min(2, activeLayer - 1)] ??
        indicators.fnLayerColors[0];
      const triggerKc = 0xc0 + activeLayer;

      for (let k = 0; k < KEY_COUNT; k++) {
        const kc = keymaps[activeLayer]?.[k] ?? 0;
        if (isFnKeyMapped(keymaps, advancedKeys, activeLayer, k)) {
          if (
            indicators.activeProfileHighlight &&
            kc >= 0xc8 &&
            kc <= 0xcf &&
            kc - 0xc8 === profile
          ) {
            frame[k] = { r: 255, g: 255, b: 255 };
          } else if (indicators.smartGroups) {
            frame[k] = classifyFnKeyColor(kc, indicators, layerColor);
          } else {
            frame[k] = { ...layerColor };
          }
        } else if ((keymaps[0]?.[k] ?? 0) === triggerKc) {
          frame[k] = { ...layerColor };
        } else if (indicators.dimUnmapped) {
          frame[k] = {
            r: frame[k].r >> 3,
            g: frame[k].g >> 3,
            b: frame[k].b >> 3,
          };
        }
      }
    }

    if (indicators.capsEnabled && indicatorPreview.kind === 'caps') {
      let found = false;
      for (let k = 0; k < KEY_COUNT; k++) {
        if ((keymaps[0]?.[k] ?? 0) === 0x37) {
          found = true;
          if (activeLayer === 0 || !isFnKeyMapped(keymaps, advancedKeys, activeLayer, k)) {
            frame[k] = { ...indicators.capsColor };
          }
        }
      }
      if (!found && (activeLayer === 0 || !isFnKeyMapped(keymaps, advancedKeys, activeLayer, 28))) {
        frame[28] = { ...indicators.capsColor };
      }
    }
  }

  // Effective master brightness respecting 70% soft cap vs 100% unlock
  const cap = rgb.brightnessUnlock ? 255 : LIBHMK_LIMITS.RGB_SOFT_CAP;
  const effB = Math.min(rgb.brightness, cap);
  const brightnessFrac = Math.max(0, Math.min(1, effB / 255));

  const colors: RgbTriple[] = frame.map((c) => [c.r, c.g, c.b] as const);
  return { colors, brightnessFrac };
}
