/**
 * Browser-local studio preferences stored in `localStorage` (not on the keyboard MCU):
 * - Onboard profile nicknames & icon names (P1..P4)
 * - Per-key physical switch travel labels (`3.4 / 3.5 / 4.0 mm`) & switch type IDs
 * - Accent color preset hex & White/Black board finish
 *
 * Gracefully degrades in SSR / Node / private-browsing environments without `localStorage`.
 */

import { LIBHMK_LIMITS } from './constants';

export type BoardFinish = 'black' | 'white';

export type SwitchTravelMm = 3.4 | 3.5 | 4.0;

export interface SwitchTravelPreset {
  readonly id: number;
  readonly name: string;
  readonly travelMm: SwitchTravelMm;
  readonly description: string;
}

export const SWITCH_TRAVEL_PRESETS: readonly SwitchTravelPreset[] = [
  { id: 3, name: 'Magnetic Jade / TTC / Kailh (3.4 mm)', travelMm: 3.4, description: 'Short-travel competitive Hall switch (3.4 mm total travel)' },
  { id: 4, name: 'Factory Wanci / Amber Pro / Huano (3.5 mm)', travelMm: 3.5, description: 'Stock MAD60 HE V2 factory switch (3.5 mm total travel)' },
  { id: 5, name: 'Hejin Magnetic Amber / Full Travel (4.0 mm)', travelMm: 4.0, description: 'Standard full-travel Hall switch (4.0 mm total travel)' },
];

export interface StudioLocalPrefs {
  readonly version: 1;
  profileNicknames: [string, string, string, string];
  profileIcons: [string, string, string, string];
  /** Per-key physical switch travel in mm (61 entries: typically 3.4, 3.5, or 4.0). */
  switchTravelMm: number[];
  /** Per-key switch type IDs (61 entries, optional metadata mirrored in backups). */
  switchTypeIds: number[];
  /** Hex accent color (e.g. `#f3d660`). */
  accentHex: string;
  /** Physical board case finish (`'black'` or `'white'`). */
  boardFinish: BoardFinish;
}

export const LOCAL_PREFS_STORAGE_KEY = 'leiifa60.studio.localPrefs.v1';

const LEGACY_PROFILE_NICKNAMES: readonly [string, string, string, string] = [
  'Esports FPS',
  'Tachyon Pro',
  'Typing Studio',
  'Analog Racing',
];

const LEGACY_PROFILE_ICONS: readonly [string, string, string, string] = [
  'crosshair',
  'zap',
  'keyboard',
  'gamepad',
];

export function createDefaultLocalPrefs(): StudioLocalPrefs {
  return {
    version: 1,
    profileNicknames: ['Profile 1', 'Profile 2', 'Profile 3', 'Profile 4'],
    profileIcons: ['keyboard', 'keyboard', 'keyboard', 'keyboard'],
    switchTravelMm: new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(3.5),
    switchTypeIds: new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(4),
    accentHex: '#f3d660',
    boardFinish: 'black',
  };
}

function safeStorage(): Storage | null {
  try {
    if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
      return globalThis.localStorage;
    }
  } catch {
    // Storage access blocked in sandboxed iframe / private mode.
  }
  return null;
}

function normalizeTuple4(input: unknown, fallback: [string, string, string, string]): [string, string, string, string] {
  if (!Array.isArray(input) || input.length < 4) {
    return [...fallback];
  }
  return [
    typeof input[0] === 'string' && input[0].trim() ? input[0] : fallback[0],
    typeof input[1] === 'string' && input[1].trim() ? input[1] : fallback[1],
    typeof input[2] === 'string' && input[2].trim() ? input[2] : fallback[2],
    typeof input[3] === 'string' && input[3].trim() ? input[3] : fallback[3],
  ];
}

function normalizeKeyNumbers(input: unknown, fallbackVal: number, min: number, max: number): number[] {
  const out = new Array<number>(LIBHMK_LIMITS.NUM_KEYS).fill(fallbackVal);
  if (!Array.isArray(input)) return out;
  const n = Math.min(input.length, LIBHMK_LIMITS.NUM_KEYS);
  for (let i = 0; i < n; i++) {
    const v = Number(input[i]);
    if (Number.isFinite(v) && v >= min && v <= max) {
      out[i] = v;
    }
  }
  return out;
}

export function normalizeLocalPrefs(raw: unknown): StudioLocalPrefs {
  const def = createDefaultLocalPrefs();
  if (!raw || typeof raw !== 'object') {
    return def;
  }
  const obj = raw as Record<string, unknown>;
  const finish: BoardFinish = obj.boardFinish === 'white' ? 'white' : 'black';
  const accentHex =
    typeof obj.accentHex === 'string' && /^#[0-9a-fA-F]{6}$/.test(obj.accentHex)
      ? obj.accentHex
      : def.accentHex;
  const rawNicknames = normalizeTuple4(obj.profileNicknames, def.profileNicknames);
  const rawIcons = normalizeTuple4(obj.profileIcons, def.profileIcons);
  const isExactLegacyNicknames = LEGACY_PROFILE_NICKNAMES.every((v, i) => rawNicknames[i] === v);
  const isExactLegacyIcons = LEGACY_PROFILE_ICONS.every((v, i) => rawIcons[i] === v);

  return {
    version: 1,
    profileNicknames: isExactLegacyNicknames ? [...def.profileNicknames] : rawNicknames,
    profileIcons: isExactLegacyIcons ? [...def.profileIcons] : rawIcons,
    switchTravelMm: normalizeKeyNumbers(obj.switchTravelMm, 3.5, 2.0, 4.5),
    switchTypeIds: normalizeKeyNumbers(obj.switchTypeIds, 4, 1, 20),
    accentHex,
    boardFinish: finish,
  };
}

export function loadLocalPrefs(): StudioLocalPrefs {
  const storage = safeStorage();
  if (!storage) return createDefaultLocalPrefs();
  try {
    const raw = storage.getItem(LOCAL_PREFS_STORAGE_KEY);
    if (!raw) return createDefaultLocalPrefs();
    return normalizeLocalPrefs(JSON.parse(raw));
  } catch {
    return createDefaultLocalPrefs();
  }
}

export function saveLocalPrefs(prefs: StudioLocalPrefs): void {
  const storage = safeStorage();
  if (!storage) return;
  try {
    storage.setItem(LOCAL_PREFS_STORAGE_KEY, JSON.stringify(normalizeLocalPrefs(prefs)));
  } catch {
    // Ignore quota / security errors.
  }
}

export function updateLocalPrefs(
  current: StudioLocalPrefs,
  patch: Partial<Omit<StudioLocalPrefs, 'version'>>,
): StudioLocalPrefs {
  const next = normalizeLocalPrefs({
    ...current,
    ...patch,
  });
  saveLocalPrefs(next);
  return next;
}

export function getKeyTravelMm(prefs: StudioLocalPrefs, keyIndex: number): number {
  const v = prefs.switchTravelMm[keyIndex];
  return typeof v === 'number' && Number.isFinite(v) && v >= 2.0 && v <= 4.5 ? v : 3.5;
}

export function setKeysTravelMm(
  prefs: StudioLocalPrefs,
  keyIndices: readonly number[],
  travelMm: number,
  switchTypeId?: number,
): StudioLocalPrefs {
  const nextTravel = [...prefs.switchTravelMm];
  const nextTypes = [...prefs.switchTypeIds];
  const inferredType = switchTypeId ?? (travelMm <= 3.42 ? 3 : travelMm <= 3.55 ? 4 : 5);
  for (const idx of keyIndices) {
    if (idx >= 0 && idx < LIBHMK_LIMITS.NUM_KEYS) {
      nextTravel[idx] = travelMm;
      nextTypes[idx] = inferredType;
    }
  }
  return updateLocalPrefs(prefs, { switchTravelMm: nextTravel, switchTypeIds: nextTypes });
}

export function setProfileMeta(
  prefs: StudioLocalPrefs,
  profileIndex: number,
  meta: { nickname?: string; icon?: string },
): StudioLocalPrefs {
  if (profileIndex < 0 || profileIndex >= LIBHMK_LIMITS.NUM_PROFILES) {
    return prefs;
  }
  const profileNicknames: [string, string, string, string] = [...prefs.profileNicknames];
  const profileIcons: [string, string, string, string] = [...prefs.profileIcons];
  if (typeof meta.nickname === 'string' && meta.nickname.trim()) {
    profileNicknames[profileIndex] = meta.nickname.trim().slice(0, 28);
  }
  if (typeof meta.icon === 'string' && meta.icon.trim()) {
    profileIcons[profileIndex] = meta.icon.trim();
  }
  return updateLocalPrefs(prefs, { profileNicknames, profileIcons });
}
