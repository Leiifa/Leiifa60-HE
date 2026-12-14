/**
 * 128-Node Macro linked-list allocator/reader/deleter and Remap preset extensions.
 *
 * Reuses safe keycode definitions and desktop remap presets from `@/data/keycodes`.
 * Mirrors `d:\Madlions\src\bin\leiifa60-he\libhmk_ui.rs` (`read_macro_chain`,
 * `free_macro_chain`) and `d:\Madlions\src\libhmk.rs` (`MacroNode`, `NUM_MACRO_NODES = 128`).
 */

import { LIBHMK_LIMITS } from '@/hid/constants';
import {
  countUsedMacroNodes,
  freeMacroChain as freeMacroChainInPlace,
} from '@/hid/draft';
import type { LibhmkAdvancedKey, LibhmkMacroNode } from '@/hid/libhmk';
import type { IconName } from '@/components/Icon';
import {
  DEFAULT_MAIN_KEYMAP,
  KC_NONE,
  KC_SP_BOOT,
  KC_TRANSPARENT,
  REMAP_PRESETS as BASE_REMAP_PRESETS,
  buildRemapPreset,
} from '@/data/keycodes';

export { countUsedMacroNodes };

export const MACRO_ACTION_PRESS = 1;
export const MACRO_ACTION_TAP = 2;
export const MACRO_ACTION_RELEASE = 3;

export const MAX_MACRO_DELAY_MS = 8191;

export interface MacroStep {
  keycode: number;
  /** 1=Press (Down), 2=Tap, 3=Release (Up) */
  action: 1 | 2 | 3;
  /** 0..8191 ms */
  delay: number;
}

export interface BoundMacroEntry {
  slotIndex: number;
  layer: number;
  keyIndex: number;
  head: number;
  steps: MacroStep[];
}

/** Read a linked list of `LibhmkMacroNode`s starting at `head`, cycle-guarded. */
export function readMacroChain(
  nodes: readonly LibhmkMacroNode[],
  head: number,
): MacroStep[] {
  const out: MacroStep[] = [];
  const visited = new Uint8Array(LIBHMK_LIMITS.NUM_MACRO_NODES);
  let cur = head;
  while (
    cur >= 0 &&
    cur < LIBHMK_LIMITS.NUM_MACRO_NODES &&
    cur < nodes.length &&
    !visited[cur]
  ) {
    visited[cur] = 1;
    const n = nodes[cur];
    if (n.action === 1 || n.action === 2 || n.action === 3) {
      out.push({
        keycode: n.keycode,
        action: n.action,
        delay: Math.max(0, Math.min(MAX_MACRO_DELAY_MS, n.delay)),
      });
    }
    if (n.next === LIBHMK_LIMITS.MACRO_NODE_NONE) break;
    cur = n.next;
  }
  return out;
}

/** Free a linked list of `LibhmkMacroNode`s in a cloned node array, cycle-guarded. */
export function freeMacroChain(
  nodes: readonly LibhmkMacroNode[],
  head: number,
): LibhmkMacroNode[] {
  const nextNodes = nodes.map((n) => ({ ...n }));
  freeMacroChainInPlace(nextNodes, head);
  return nextNodes;
}

/** List all bound on-key macros on a given layer (`0..3`). */
export function getBoundMacrosOnLayer(
  advancedKeys: readonly LibhmkAdvancedKey[],
  macros: readonly LibhmkMacroNode[],
  layer: number,
): BoundMacroEntry[] {
  const out: BoundMacroEntry[] = [];
  for (let slotIndex = 0; slotIndex < advancedKeys.length; slotIndex++) {
    const ak = advancedKeys[slotIndex];
    if (ak.layer === layer && ak.data.kind === 'macro') {
      out.push({
        slotIndex,
        layer: ak.layer,
        keyIndex: ak.key,
        head: ak.data.head,
        steps: readMacroChain(macros, ak.data.head),
      });
    }
  }
  return out;
}

export interface AllocateMacroResult {
  ok: true;
  macros: LibhmkMacroNode[];
  advancedKeys: LibhmkAdvancedKey[];
  slotIndex: number;
  head: number;
}

export interface AllocateMacroError {
  ok: false;
  error: string;
}

/**
 * Atomically binds `steps` to `(layer, keyIndex)` inside `macros[128]` and `advancedKeys[32]`:
 * - Frees any existing macro chain already bound to `(layer, keyIndex)`.
 * - Allocates free nodes from the 128-node pool.
 * - Reuses the existing AK slot on `(layer, keyIndex)` or claims the first empty AK slot.
 */
export function bindMacroToKey(
  currentMacros: readonly LibhmkMacroNode[],
  currentAdvancedKeys: readonly LibhmkAdvancedKey[],
  layer: number,
  keyIndex: number,
  steps: readonly MacroStep[],
): AllocateMacroResult | AllocateMacroError {
  if (steps.length === 0) {
    return { ok: false, error: 'Add at least one step before binding a macro.' };
  }

  let nextMacros = currentMacros.map((n) => ({ ...n }));
  const nextAks = currentAdvancedKeys.map((ak) => ({ ...ak }));

  // Check if `(layer, keyIndex)` already has an advanced key slot
  let targetSlot = nextAks.findIndex(
    (ak) => ak.data.kind !== 'none' && ak.layer === layer && ak.key === keyIndex,
  );

  if (targetSlot >= 0) {
    const existing = nextAks[targetSlot];
    if (existing.data.kind === 'macro') {
      nextMacros = freeMacroChain(nextMacros, existing.data.head);
    }
  } else {
    targetSlot = nextAks.findIndex((ak) => ak.data.kind === 'none');
    if (targetSlot < 0) {
      return {
        ok: false,
        error: 'All 32 Advanced Key slots are full. Delete an unused slot first.',
      };
    }
  }

  // Find free macro nodes
  const freeIndices: number[] = [];
  for (let i = 0; i < nextMacros.length && freeIndices.length < steps.length; i++) {
    if (nextMacros[i].action === 0) {
      freeIndices.push(i);
    }
  }

  if (freeIndices.length < steps.length) {
    return {
      ok: false,
      error: `Not enough macro steps free. Need ${steps.length}, only ${freeIndices.length} of ${LIBHMK_LIMITS.NUM_MACRO_NODES} available.`,
    };
  }

  for (let i = 0; i < steps.length; i++) {
    const nodeIdx = freeIndices[i];
    const nextPtr =
      i + 1 < steps.length ? freeIndices[i + 1] : LIBHMK_LIMITS.MACRO_NODE_NONE;
    nextMacros[nodeIdx] = {
      keycode: steps[i].keycode & 0xff,
      action: steps[i].action,
      delay: Math.max(0, Math.min(MAX_MACRO_DELAY_MS, Math.round(steps[i].delay))),
      next: nextPtr,
    };
  }

  const head = freeIndices[0];
  nextAks[targetSlot] = {
    layer,
    key: keyIndex,
    data: { kind: 'macro', head },
  };

  return {
    ok: true,
    macros: nextMacros,
    advancedKeys: nextAks,
    slotIndex: targetSlot,
    head,
  };
}

/** Delete a bound macro at `slotIndex` and free all of its linked nodes. */
export function deleteBoundMacroSlot(
  currentMacros: readonly LibhmkMacroNode[],
  currentAdvancedKeys: readonly LibhmkAdvancedKey[],
  slotIndex: number,
): { macros: LibhmkMacroNode[]; advancedKeys: LibhmkAdvancedKey[] } {
  const nextAks = currentAdvancedKeys.map((ak) => ({ ...ak }));
  const target = nextAks[slotIndex];
  let nextMacros = currentMacros.map((n) => ({ ...n }));
  if (target && target.data.kind === 'macro') {
    nextMacros = freeMacroChain(nextMacros, target.data.head);
    nextAks[slotIndex] = { layer: 0, key: 0, data: { kind: 'none' } };
  }
  return { macros: nextMacros, advancedKeys: nextAks };
}

// ---------------------------------------------------------------------------
// Extended Remap Presets (7 exact desktop presets + HHKB & Mac Swap)
// ---------------------------------------------------------------------------

export interface StudioRemapPreset {
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  readonly description: string;
  readonly warnOnBase?: boolean;
  readonly build: () => number[];
}

export const STUDIO_REMAP_PRESETS: readonly StudioRemapPreset[] = [
  ...BASE_REMAP_PRESETS.slice(0, 2).map((p) => ({
    id: `desktop-${p.id}`,
    label: p.name,
    icon: p.icon,
    description: p.description,
    warnOnBase: p.intendedForFnLayer,
    build: () => buildRemapPreset(p.id),
  })),
  {
    id: 'hhkb',
    label: 'HHKB',
    icon: 'keyboard',
    description: 'Maps Caps to L-Ctrl, Backslash to Backspace, and top-right to Grave',
    build: () => {
      const km = [...DEFAULT_MAIN_KEYMAP];
      km[28] = 0x7b; // Caps -> L-Ctrl
      km[13] = 0x33; // Backspace -> `
      km[27] = 0x28; // \ -> Backspace
      return km;
    },
  },
  {
    id: 'mac-swap',
    label: 'Mac Swap',
    icon: 'settings',
    description: 'Swaps Alt and Win for macOS Option and Command modifiers',
    build: () => {
      const km = [...DEFAULT_MAIN_KEYMAP];
      km[54] = 0x7d; // L-Win pos -> L-Alt (Option)
      km[55] = 0x7e; // L-Alt pos -> L-Win (Command)
      km[57] = 0x82; // R-Alt pos -> R-Win (Command)
      km[58] = 0x81; // Menu pos -> R-Alt (Option)
      return km;
    },
  },
  ...BASE_REMAP_PRESETS.slice(2).map((p) => ({
    id: `desktop-${p.id}`,
    label: p.name,
    icon: p.icon,
    description: p.description,
    warnOnBase: p.intendedForFnLayer,
    build: () => buildRemapPreset(p.id),
  })),
];

export function keymapsEqual(a: readonly number[], b: readonly number[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

/** Layer visibility helper matching `libhmk_ui.rs` (`layer_has_bindings`). */
export function layerHasBindings(
  keymap: readonly number[] | undefined,
  layerIdx: number,
): boolean {
  if (layerIdx === 0) return true;
  if (!keymap) return false;
  return keymap.some(
    (kc) => kc !== KC_NONE && kc !== KC_TRANSPARENT && kc !== KC_SP_BOOT,
  );
}
