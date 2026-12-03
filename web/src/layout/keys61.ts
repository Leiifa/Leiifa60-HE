/**
 * Exact 61-key ANSI MAD60 HE V2 Ultra physical layout and matrix mapping.
 *
 * Mirrors:
 * - `d:\Madlions\src\features\keymap.rs` (`LAYOUT`, `EMPTY_POSITIONS`)
 * - `d:\Madlions\src\proto.rs` (`ROWS = 5`, `COLS = 14`, `KEYS = 70`)
 * - `d:\Madlions\src\bin\leiifa60-he\keyboard.rs` (`UNIT`, `CASE_W`, `CASE_H`, `short_label`)
 * - `d:\Madlions\src\libhmk.rs` (`NUM_KEYS = 61`, `RGB_LED_COUNT = 61`)
 *
 * Matrix note:
 * The Stock HE 1.01 protocol addresses a 5×14 = 70-slot matrix (`row * 14 + col`),
 * while Custom `libhmk` addresses dense physical key indices `0..60`.
 * Nine matrix slots have no physical switch, notably `(2, 12)` (matrixIndex 40,
 * the unused ISO-Enter slot used as spare storage by the stock firmware).
 * Always preserve empty matrix slots untouched on stock writes!
 */

export const MATRIX_ROWS = 5;
export const MATRIX_COLS = 14;
export const MATRIX_SLOTS = MATRIX_ROWS * MATRIX_COLS; // 70
export const KEY_COUNT = 61;

/** Reference pixel geometry from `keyboard.rs` (15u × 5u plate inside 1000×384 chassis). */
export const KEYBOARD_GEOMETRY = {
  unit: 63,
  x0: 36,
  y0: 18,
  caseW: 1000,
  caseH: 384,
  lip: 44,
  gap: 3,
  earX: 14,
  earH: 132,
  totalUnitsX: 15,
  totalUnitsY: 5,
} as const;

/**
 * The 9 matrix slots with no physical switch on the 61-key ANSI MAD60 HE V2.
 * Slot `(2, 12)` (matrixIndex 40) is the primary unused ISO-Enter position;
 * stock firmware also stores internal scratch data in `(2, 12)`, `(3, 0)`, `(3, 2)`.
 */
export const EMPTY_MATRIX_SLOTS: readonly (readonly [row: number, col: number])[] = [
  [2, 12],
  [3, 0],
  [3, 2],
  [4, 3],
  [4, 4],
  [4, 5],
  [4, 7],
  [4, 8],
  [4, 13],
] as const;

/** Prominent empty matrix slot (row 2, col 12 -> matrixIndex 40) that must be preserved. */
export const EMPTY_SLOT_2_12 = {
  row: 2,
  col: 12,
  matrixIndex: 2 * MATRIX_COLS + 12, // 40
} as const;

export const EMPTY_MATRIX_INDICES: ReadonlySet<number> = new Set(
  EMPTY_MATRIX_SLOTS.map(([r, c]) => r * MATRIX_COLS + c),
);

export interface Key61 {
  /** Dense physical & libhmk LED/key index (`0..60`). */
  readonly index: number;
  /** Electrical matrix row (`0..4`). */
  readonly row: number;
  /** Electrical matrix column (`0..13`). */
  readonly col: number;
  /** Stock 70-slot matrix index (`row * 14 + col`). */
  readonly matrixIndex: number;
  /** Full canonical key name (matches `keymap.rs` `PhysicalKey.label`). */
  readonly label: string;
  /** Concise keycap legend (matches `keyboard.rs` `short_label`). */
  readonly shortLabel: string;
  /** Optional shifted or secondary legend printed on ANSI keycaps. */
  readonly sublabel?: string;
  /** Optional default Fn-layer legend hint. */
  readonly fnLabel?: string;
  /** Horizontal start coordinate in keycap units (`0..15`). */
  readonly x: number;
  /** Vertical start coordinate in keycap units (`0..4`). */
  readonly y: number;
  /** Keycap width in standard units (`1.0` .. `6.25`). */
  readonly width: number;
  /** Keycap height in standard units (`1.0`). */
  readonly height: number;
  /** Stock HE 1.01 4-layer factory default keycodes (`null` = transparent/none). */
  readonly stockDefaults: readonly [number | null, number | null, number | null, number | null];
}

interface RawKeyDef {
  row: number;
  col: number;
  label: string;
  shortLabel?: string;
  sublabel?: string;
  fnLabel?: string;
  width: number;
  stockDefaults: readonly [number | null, number | null, number | null, number | null];
}

const RAW_KEYS: readonly RawKeyDef[] = [
  // Row 0 (14 keys, sum = 15.0u)
  { row: 0, col: 0, label: 'Esc', sublabel: '~', fnLabel: '`', width: 1.0, stockDefaults: [0x0029, 0x0035, 0x0029, 0x0035] },
  { row: 0, col: 1, label: '1', sublabel: '!', fnLabel: 'F1', width: 1.0, stockDefaults: [0x001e, 0x003a, 0x001e, 0x003a] },
  { row: 0, col: 2, label: '2', sublabel: '@', fnLabel: 'F2', width: 1.0, stockDefaults: [0x001f, 0x003b, 0x001f, 0x003b] },
  { row: 0, col: 3, label: '3', sublabel: '#', fnLabel: 'F3', width: 1.0, stockDefaults: [0x0020, 0x003c, 0x0020, 0x003c] },
  { row: 0, col: 4, label: '4', sublabel: '$', fnLabel: 'F4', width: 1.0, stockDefaults: [0x0021, 0x003d, 0x0021, 0x003d] },
  { row: 0, col: 5, label: '5', sublabel: '%', fnLabel: 'F5', width: 1.0, stockDefaults: [0x0022, 0x003e, 0x0022, 0x003e] },
  { row: 0, col: 6, label: '6', sublabel: '^', fnLabel: 'F6', width: 1.0, stockDefaults: [0x0023, 0x003f, 0x0023, 0x003f] },
  { row: 0, col: 7, label: '7', sublabel: '&', fnLabel: 'F7', width: 1.0, stockDefaults: [0x0024, 0x0040, 0x0024, 0x0040] },
  { row: 0, col: 8, label: '8', sublabel: '*', fnLabel: 'F8', width: 1.0, stockDefaults: [0x0025, 0x0041, 0x0025, 0x0041] },
  { row: 0, col: 9, label: '9', sublabel: '(', fnLabel: 'F9', width: 1.0, stockDefaults: [0x0026, 0x0042, 0x0026, 0x0042] },
  { row: 0, col: 10, label: '0', sublabel: ')', fnLabel: 'F10', width: 1.0, stockDefaults: [0x0027, 0x0043, 0x0027, 0x0043] },
  { row: 0, col: 11, label: '-', sublabel: '_', fnLabel: 'F11', width: 1.0, stockDefaults: [0x002d, 0x0044, 0x002d, 0x0044] },
  { row: 0, col: 12, label: '=', sublabel: '+', fnLabel: 'F12', width: 1.0, stockDefaults: [0x002e, 0x0045, 0x002e, 0x0045] },
  { row: 0, col: 13, label: 'Backspace', width: 2.0, stockDefaults: [0x002a, null, 0x002a, null] },

  // Row 1 (14 keys, sum = 15.0u)
  { row: 1, col: 0, label: 'Tab', fnLabel: 'RGB', width: 1.5, stockDefaults: [0x002b, 0x7820, 0x002b, 0x7820] },
  { row: 1, col: 1, label: 'Q', fnLabel: 'Bri+', width: 1.0, stockDefaults: [0x0014, 0x7827, 0x0014, 0x7827] },
  { row: 1, col: 2, label: 'W', fnLabel: 'Mode+', width: 1.0, stockDefaults: [0x001a, 0x7821, 0x001a, 0x7821] },
  { row: 1, col: 3, label: 'E', fnLabel: 'Hue+', width: 1.0, stockDefaults: [0x0008, 0x7823, 0x0008, 0x7823] },
  { row: 1, col: 4, label: 'R', width: 1.0, stockDefaults: [0x0015, null, 0x0015, 0x00c2] },
  { row: 1, col: 5, label: 'T', width: 1.0, stockDefaults: [0x0017, null, 0x0017, 0x00be] },
  { row: 1, col: 6, label: 'Y', width: 1.0, stockDefaults: [0x001c, null, 0x001c, 0x00bd] },
  { row: 1, col: 7, label: 'U', width: 1.0, stockDefaults: [0x0018, null, 0x0018, 0x00ac] },
  { row: 1, col: 8, label: 'I', width: 1.0, stockDefaults: [0x000c, null, 0x000c, 0x00ae] },
  { row: 1, col: 9, label: 'O', width: 1.0, stockDefaults: [0x0012, null, 0x0012, 0x00ab] },
  { row: 1, col: 10, label: 'P', width: 1.0, stockDefaults: [0x0013, null, 0x0013, 0x00a8] },
  { row: 1, col: 11, label: '[', sublabel: '{', width: 1.0, stockDefaults: [0x002f, null, 0x002f, 0x00aa] },
  { row: 1, col: 12, label: ']', sublabel: '}', width: 1.0, stockDefaults: [0x0030, null, 0x0030, 0x00a9] },
  { row: 1, col: 13, label: '\\', sublabel: '|', width: 1.5, stockDefaults: [0x0031, null, 0x0031, null] },

  // Row 2 (13 keys, sum = 15.0u; matrix slot (2, 12) is EMPTY)
  { row: 2, col: 0, label: 'Caps Lock', shortLabel: 'Caps', width: 1.75, stockDefaults: [0x0039, null, 0x0039, null] },
  { row: 2, col: 1, label: 'A', fnLabel: 'Bri-', width: 1.0, stockDefaults: [0x0004, 0x7828, 0x0004, 0x7828] },
  { row: 2, col: 2, label: 'S', fnLabel: 'Mode-', width: 1.0, stockDefaults: [0x0016, 0x7822, 0x0016, 0x7822] },
  { row: 2, col: 3, label: 'D', fnLabel: 'Hue-', width: 1.0, stockDefaults: [0x0007, 0x7824, 0x0007, 0x7824] },
  { row: 2, col: 4, label: 'F', width: 1.0, stockDefaults: [0x0009, null, 0x0009, null] },
  { row: 2, col: 5, label: 'G', width: 1.0, stockDefaults: [0x000a, null, 0x000a, null] },
  { row: 2, col: 6, label: 'H', width: 1.0, stockDefaults: [0x000b, null, 0x000b, null] },
  { row: 2, col: 7, label: 'J', width: 1.0, stockDefaults: [0x000d, null, 0x000d, null] },
  { row: 2, col: 8, label: 'K', width: 1.0, stockDefaults: [0x000e, null, 0x000e, null] },
  { row: 2, col: 9, label: 'L', width: 1.0, stockDefaults: [0x000f, null, 0x000f, null] },
  { row: 2, col: 10, label: ';', sublabel: ':', width: 1.0, stockDefaults: [0x0033, null, 0x0033, null] },
  { row: 2, col: 11, label: "'", sublabel: '"', width: 1.0, stockDefaults: [0x0034, null, 0x0034, null] },
  { row: 2, col: 13, label: 'Enter', width: 2.25, stockDefaults: [0x0028, null, 0x0028, null] },

  // Row 3 (12 keys, sum = 15.0u; matrix slots (3, 0) and (3, 2) are EMPTY)
  { row: 3, col: 1, label: 'Left Shift', shortLabel: 'L-Shift', width: 2.25, stockDefaults: [0x00e1, null, 0x00e1, null] },
  { row: 3, col: 3, label: 'Z', width: 1.0, stockDefaults: [0x001d, null, 0x001d, null] },
  { row: 3, col: 4, label: 'X', width: 1.0, stockDefaults: [0x001b, null, 0x001b, null] },
  { row: 3, col: 5, label: 'C', width: 1.0, stockDefaults: [0x0006, null, 0x0006, null] },
  { row: 3, col: 6, label: 'V', width: 1.0, stockDefaults: [0x0019, null, 0x0019, null] },
  { row: 3, col: 7, label: 'B', width: 1.0, stockDefaults: [0x0005, null, 0x0005, null] },
  { row: 3, col: 8, label: 'N', fnLabel: 'NKRO', width: 1.0, stockDefaults: [0x0011, 0x7e04, 0x0011, 0x7e04] },
  { row: 3, col: 9, label: 'M', fnLabel: 'Mac', width: 1.0, stockDefaults: [0x0010, 0x7e02, 0x0010, 0x7e02] },
  { row: 3, col: 10, label: ',', sublabel: '<', width: 1.0, stockDefaults: [0x0036, null, 0x0036, null] },
  { row: 3, col: 11, label: '.', sublabel: '>', width: 1.0, stockDefaults: [0x0037, null, 0x0037, null] },
  { row: 3, col: 12, label: '/', sublabel: '?', width: 1.0, stockDefaults: [0x0038, null, 0x0038, null] },
  { row: 3, col: 13, label: 'Right Shift', shortLabel: 'R-Shift', fnLabel: 'WASD', width: 2.75, stockDefaults: [0x00e5, 0x7e01, 0x00e5, 0x7e01] },

  // Row 4 (8 keys, sum = 15.0u; matrix slots (4,3),(4,4),(4,5),(4,7),(4,8),(4,13) are EMPTY)
  { row: 4, col: 0, label: 'Left Ctrl', shortLabel: 'L-Ctrl', width: 1.25, stockDefaults: [0x00e0, null, 0x00e0, null] },
  { row: 4, col: 1, label: 'Left Win', shortLabel: 'Win', fnLabel: 'Lock', width: 1.25, stockDefaults: [0x00e3, 0x7e03, 0x00e2, null] },
  { row: 4, col: 2, label: 'Left Alt', shortLabel: 'Alt', width: 1.25, stockDefaults: [0x00e2, null, 0x00e3, null] },
  { row: 4, col: 6, label: 'Space', width: 6.25, stockDefaults: [0x002c, null, 0x002c, null] },
  { row: 4, col: 9, label: 'Right Alt', shortLabel: 'R-Alt', width: 1.25, stockDefaults: [0x00e6, null, 0x00e7, null] },
  { row: 4, col: 10, label: 'Menu', width: 1.25, stockDefaults: [0x0065, null, 0x0065, null] },
  { row: 4, col: 11, label: 'Right Ctrl', shortLabel: 'R-Ctrl', width: 1.25, stockDefaults: [0x00e4, null, 0x00e4, null] },
  { row: 4, col: 12, label: 'Fn', width: 1.25, stockDefaults: [0x5221, null, 0x5223, null] },
];

function buildKeys61(): readonly Key61[] {
  let currentRow = -1;
  let xCursor = 0;
  return RAW_KEYS.map((k, index): Key61 => {
    if (k.row !== currentRow) {
      currentRow = k.row;
      xCursor = 0;
    }
    const x = xCursor;
    xCursor += k.width;
    return {
      index,
      row: k.row,
      col: k.col,
      matrixIndex: k.row * MATRIX_COLS + k.col,
      label: k.label,
      shortLabel: k.shortLabel ?? k.label,
      sublabel: k.sublabel,
      fnLabel: k.fnLabel,
      x,
      y: k.row,
      width: k.width,
      height: 1,
      stockDefaults: k.stockDefaults,
    };
  });
}

/** Exact 61-key ANSI MAD60 HE V2 layout in dense physical / libhmk LED order (`0..60`). */
export const KEYS_61: readonly Key61[] = buildKeys61();

/** Lookup map from Stock 70-slot matrix index (`row * 14 + col`) to `Key61`. */
export const KEY_BY_MATRIX_INDEX: ReadonlyMap<number, Key61> = new Map(
  KEYS_61.map((k) => [k.matrixIndex, k]),
);

/** Dense 61-entry array mapping `libhmk` key index `0..60` -> Stock matrix index `0..69`. */
export const MATRIX_INDEX_BY_KEY: readonly number[] = KEYS_61.map((k) => k.matrixIndex);

export function matrixIndexOf(row: number, col: number): number {
  return row * MATRIX_COLS + col;
}

export function keyByIndex(index: number): Key61 | undefined {
  return KEYS_61[index];
}

export function keyByMatrix(row: number, col: number): Key61 | undefined {
  return KEY_BY_MATRIX_INDEX.get(matrixIndexOf(row, col));
}

export function isEmptyMatrixSlot(row: number, col: number): boolean {
  return EMPTY_MATRIX_INDICES.has(matrixIndexOf(row, col));
}
