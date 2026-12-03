/**
 * Obsidian-Slate precision dark design tokens, 8 WCAG-AA accent presets,
 * and White/Black MAD60 HE V2 chassis finish palettes.
 *
 * Mirrors `src/bin/leiifa60-he/theme.rs` and `src/bin/leiifa60-he/keyboard.rs`.
 */

import type { IconName } from '@/components/Icon';

export const NATIVE_RELEASE_URL = 'https://github.com/Leiifa/Leiifa60-HE/releases';

export type ProfileIconId =
  | 'crosshair'
  | 'zap'
  | 'keyboard'
  | 'gamepad'
  | 'light'
  | 'switch';

export interface ProfileIconOption {
  readonly id: ProfileIconId;
  readonly icon: IconName;
  readonly label: string;
}

export const PROFILE_ICON_CATALOG: readonly ProfileIconOption[] = [
  { id: 'crosshair', icon: 'ak-rs', label: 'FPS' },
  { id: 'zap', icon: 'rapid', label: 'Tachyon' },
  { id: 'keyboard', icon: 'keyboard', label: 'Typing' },
  { id: 'gamepad', icon: 'mouse', label: 'Gamepad' },
  { id: 'light', icon: 'lighting', label: 'RGB' },
  { id: 'switch', icon: 'switch', label: 'Switches' },
] as const;

const LEGACY_PROFILE_ICON_MAP: Readonly<Record<string, ProfileIconId>> = {
  crosshair: 'crosshair',
  quick: 'crosshair',
  zap: 'zap',
  rapid: 'zap',
  keyboard: 'keyboard',
  gamepad: 'gamepad',
  advanced: 'gamepad',
  light: 'light',
  lighting: 'light',
  switch: 'switch',
  settings: 'switch',
};

/** Normalize canonical and legacy profile icon IDs to the 6 shared catalog IDs. */
export function normalizeProfileIcon(id: string | undefined): ProfileIconId {
  if (!id) return 'keyboard';
  return LEGACY_PROFILE_ICON_MAP[id.trim().toLowerCase()] ?? 'keyboard';
}

/** Resolve a canonical or legacy profile icon ID to an SVG glyph `IconName`. */
export function resolveProfileIconGlyph(id: string | undefined): IconName {
  const normalized = normalizeProfileIcon(id);
  return PROFILE_ICON_CATALOG.find((opt) => opt.id === normalized)?.icon ?? 'keyboard';
}

export const COLORS = {
  // 4-tier Obsidian-Slate surface hierarchy
  bg: '#0D0F13',
  rail: '#0A0C10',
  surfaceChrome: '#11141A',
  panel: '#151921',
  panelTop: '#11141A',
  panelHi: '#1D222D',
  panelHover: '#252B38',
  field: '#0E1116',

  // Hairlines & control tracks
  lineSubtle: '#1E232E',
  line: '#272D3A',
  track: '#2A3140',

  // Accent & typography inks (WCAG AA >= 4.5:1 across all target surfaces)
  defaultAccent: '#F3D660',
  text: '#F2F4F8',
  body: '#BEC5D1',
  muted: '#949EAD',
  faint: '#7A8496',

  // Semantic status inks & tinted pill surfaces
  ok: '#4ADE80',
  okBg: '#10271C',
  okBorder: '#1E4B34',
  warn: '#F5B841',
  warnBg: '#2A200E',
  warnBorder: '#58421A',
  bad: '#F87171',
  badBg: '#2C1418',
  badBorder: '#5A252D',
} as const;

export interface AccentPreset {
  readonly id: string;
  readonly name: string;
  readonly hex: string;
}

/** Curated accent colour presets shown in General Settings (all WCAG AA >= 4.5:1). */
export const ACCENT_PRESETS: readonly AccentPreset[] = [
  { id: 'amber', name: 'Leiifa Amber', hex: '#F3D660' },
  { id: 'cyan', name: 'Electric Cyan', hex: '#38BDF8' },
  { id: 'mint', name: 'Cyber Mint', hex: '#2DD4BF' },
  { id: 'green', name: 'Neon Green', hex: '#4ADE80' },
  { id: 'violet', name: 'Vivid Violet', hex: '#C084FC' },
  { id: 'pink', name: 'Synthwave Pink', hex: '#F472B6' },
  { id: 'orange', name: 'Ember Orange', hex: '#FB923C' },
  { id: 'crimson', name: 'Crimson Red', hex: '#F87171' },
] as const;

export type BoardFinishId = 'white' | 'black';

export interface BoardFinishTokens {
  readonly id: BoardFinishId;
  readonly label: string;
  readonly case: string;
  readonly caseEdge: string;
  readonly lip: string;
  readonly plate: string;
  readonly plateEdge: string;
  readonly plateLighting: string;
  readonly plateLightingEdge: string;
  readonly key: string;
  readonly keySide: string;
  readonly legend: string;
  readonly notch: string;
  readonly caseTopGlint: string;
  readonly capBorder: string;
  readonly capTopGlint: string;
  readonly hoverBorder: string;
}

/** White & Black MAD60 HE V2 machined chassis + keycap palettes (from `keyboard.rs`). */
export const BOARD_FINISHES: Readonly<Record<BoardFinishId, BoardFinishTokens>> = {
  white: {
    id: 'white',
    label: 'White',
    case: '#EEF0F4',
    caseEdge: '#D0D5DF',
    lip: '#E1E4EB',
    plate: '#BEC4D0',
    plateEdge: '#AAB1BF',
    plateLighting: '#32343C',
    plateLightingEdge: '#454956',
    key: '#F9FAFC',
    keySide: '#D9DEE8',
    legend: '#1B1E26',
    notch: '#C6CCD8',
    caseTopGlint: 'rgba(255, 255, 255, 0.80)',
    capBorder: 'rgba(0, 0, 0, 0.09)',
    capTopGlint: 'rgba(255, 255, 255, 0.67)',
    hoverBorder: 'rgba(27, 30, 38, 0.40)',
  },
  black: {
    id: 'black',
    label: 'Black',
    case: '#1E2128',
    caseEdge: '#313744',
    lip: '#171A20',
    plate: '#0C0E12',
    plateEdge: '#2A303C',
    plateLighting: '#0A0B0D',
    plateLightingEdge: '#222630',
    key: '#262B34',
    keySide: '#191D24',
    legend: '#E8ECF4',
    notch: '#11141A',
    caseTopGlint: 'rgba(255, 255, 255, 0.09)',
    capBorder: 'rgba(255, 255, 255, 0.04)',
    capTopGlint: 'rgba(255, 255, 255, 0.13)',
    hoverBorder: '#6E7685',
  },
} as const;

export function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '');
  const num = Number.parseInt(clean, 16);
  if (Number.isNaN(num) || clean.length !== 6) {
    return [0xf3, 0xd6, 0x60];
  }
  return [(num >> 16) & 0xff, (num >> 8) & 0xff, num & 0xff];
}

export function formatHexRgb(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    '#' +
    [clamp(r), clamp(g), clamp(b)]
      .map((v) => v.toString(16).padStart(2, '0'))
      .join('')
      .toUpperCase()
  );
}

/** Convert a `#RRGGBB` hex colour to an `rgba(r, g, b, alpha)` CSS string. */
export function hexToRgba(hex: string, alpha: number): string {
  const [r, g, b] = parseHexRgb(hex);
  const clampedAlpha = Math.max(0, Math.min(1, Number.isFinite(alpha) ? alpha : 1));
  return `rgba(${r}, ${g}, ${b}, ${clampedAlpha})`;
}

/** Slightly lighter tint (+22% toward white) for primary button hover states. */
export function computeAccentHover(hex: string): string {
  const [r, g, b] = parseHexRgb(hex);
  const lift = (v: number) => v + (255 - v) * 0.22;
  return formatHexRgb(lift(r), lift(g), lift(b));
}

function relativeLuminance(hex: string): number {
  const [r, g, b] = parseHexRgb(hex);
  const lin = (v: number) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

export function contrastRatio(a: string, b: string): number {
  const la = relativeLuminance(a);
  const lb = relativeLuminance(b);
  const hi = Math.max(la, lb);
  const lo = Math.min(la, lb);
  return (hi + 0.05) / (lo + 0.05);
}

/** True when `hex` achieves WCAG AA >= 4.5:1 contrast against the `#151921` panel surface. */
export function isAccentContrastSafe(hex: string): boolean {
  return contrastRatio(hex, COLORS.panel) >= 4.5;
}

/** Contrasting text/icon ink drawn on top of `accent` using exact WCAG 2.1 contrast ratio. */
export function computeOnAccent(hex: string): '#1A1A1A' | '#FFFFFF' {
  return contrastRatio('#1A1A1A', hex) >= contrastRatio('#FFFFFF', hex) ? '#1A1A1A' : '#FFFFFF';
}

/** Darken light accents for legibility on white keycaps (mirrors `keyboard.rs`). */
export function readableAccentOnWhite(hex: string): string {
  const [r, g, b] = parseHexRgb(hex);
  const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  if (lum > 0.38) {
    const k = 0.35 / lum;
    return formatHexRgb(r * k, g * k, b * k);
  }
  return formatHexRgb(r, g, b);
}

export const ACCENT_STORAGE_KEY = 'leiifa60.accent';

/** Apply the active accent colour to CSS custom properties on `:root`. */
export function applyAccentCssVars(hex: string, root?: HTMLElement): void {
  const el = root ?? (typeof document !== 'undefined' ? document.documentElement : null);
  if (!el) return;
  const [r, g, b] = parseHexRgb(hex);
  const normalized = formatHexRgb(r, g, b);
  el.style.setProperty('--accent', normalized);
  el.style.setProperty('--accent-hover', computeAccentHover(normalized));
  el.style.setProperty('--on-accent', computeOnAccent(normalized));
  el.style.setProperty('--accent-rgb', `${r}, ${g}, ${b}`);
}

export function saveAccent(hex: string): string {
  const [r, g, b] = parseHexRgb(hex);
  const normalized = formatHexRgb(r, g, b);
  applyAccentCssVars(normalized);
  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(ACCENT_STORAGE_KEY, normalized);
    } catch {
      // Ignore storage access errors
    }
  }
  return normalized;
}
