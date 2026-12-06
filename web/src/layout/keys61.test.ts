import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { ICON_NAMES } from '../components/Icon';
import { ACCENT_PRESETS, BOARD_FINISHES, COLORS, computeOnAccent } from '../theme/tokens';
import {
  EMPTY_MATRIX_SLOTS,
  EMPTY_SLOT_2_12,
  KEY_BY_MATRIX_INDEX,
  KEY_COUNT,
  KEYS_61,
  MATRIX_COLS,
  MATRIX_INDEX_BY_KEY,
  MATRIX_ROWS,
  MATRIX_SLOTS,
  isEmptyMatrixSlot,
  keyByIndex,
  keyByMatrix,
} from './keys61';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webRoot = path.resolve(__dirname, '../..');

describe('61-key ANSI MAD60 HE V2 layout', () => {
  it('defines exactly 61 physical keys and 9 empty slots totaling 70 matrix positions', () => {
    expect(KEYS_61).toHaveLength(KEY_COUNT);
    expect(KEY_COUNT).toBe(61);
    expect(EMPTY_MATRIX_SLOTS).toHaveLength(9);
    expect(MATRIX_ROWS * MATRIX_COLS).toBe(MATRIX_SLOTS);
    expect(KEY_COUNT + EMPTY_MATRIX_SLOTS.length).toBe(MATRIX_SLOTS);
    expect(KEY_BY_MATRIX_INDEX.size).toBe(61);
    expect(MATRIX_INDEX_BY_KEY).toHaveLength(61);
  });

  it('has contiguous indices 0..60 and every row totals exactly 15.0 keycap units', () => {
    const rowWidths = [0, 0, 0, 0, 0];
    KEYS_61.forEach((k, idx) => {
      expect(k.index).toBe(idx);
      expect(k.matrixIndex).toBe(k.row * MATRIX_COLS + k.col);
      expect(k.x).toBeCloseTo(rowWidths[k.row], 6);
      expect(k.y).toBe(k.row);
      expect(isEmptyMatrixSlot(k.row, k.col)).toBe(false);
      rowWidths[k.row] += k.width;
    });
    for (const w of rowWidths) {
      expect(w).toBeCloseTo(15.0, 6);
    }
  });

  it('marks (2,12) and all empty slots absent from KEYS_61', () => {
    expect(EMPTY_SLOT_2_12).toEqual({ row: 2, col: 12, matrixIndex: 40 });
    expect(isEmptyMatrixSlot(2, 12)).toBe(true);
    expect(keyByMatrix(2, 12)).toBeUndefined();
    for (const [r, c] of EMPTY_MATRIX_SLOTS) {
      expect(isEmptyMatrixSlot(r, c)).toBe(true);
      expect(keyByMatrix(r, c)).toBeUndefined();
    }
    expect(keyByIndex(0)?.label).toBe('Esc');
    expect(keyByIndex(60)?.label).toBe('Fn');
  });
});

describe('design tokens & static assets', () => {
  it('matches Obsidian-Slate base, Leiifa Amber accent, 8 presets, and White/Black finishes', () => {
    expect(COLORS.bg).toBe('#0D0F13');
    expect(COLORS.defaultAccent).toBe('#F3D660');
    expect(ACCENT_PRESETS).toHaveLength(8);
    expect(computeOnAccent(COLORS.defaultAccent)).toBe('#1A1A1A');
    expect(BOARD_FINISHES.white.case).toBe('#EEF0F4');
    expect(BOARD_FINISHES.black.case).toBe('#1E2128');
  });

  it('bundles all 70 SVG icons in public/icons/', () => {
    expect(ICON_NAMES.length).toBe(70);
    for (const name of ICON_NAMES) {
      const p = path.join(webRoot, 'public', 'icons', `${name}.svg`);
      expect(fs.existsSync(p), `missing icon ${name}.svg`).toBe(true);
    }
  });

  it('bundles exact verified Stage 4 v2.11 firmware binary and valid manifest.json', () => {
    const fwPath = path.join(webRoot, 'public', 'firmware', 'mad60he-v2-stage4-rgb-iap.bin');
    const bytes = fs.readFileSync(fwPath);
    expect(bytes.length).toBe(53150);
    const sha = createHash('sha256').update(bytes).digest('hex').toUpperCase();
    expect(sha).toBe('CB3133D0057ED8E905CC07A436860D30384897508FA911836097C4859C9E6E6E');

    const manifest = JSON.parse(
      fs.readFileSync(path.join(webRoot, 'public', 'firmware', 'manifest.json'), 'utf8'),
    );
    expect(manifest.custom.version).toBe('v2.11');
    expect(manifest.custom.size).toBe(53150);
    expect(manifest.custom.pages).toBe(26);
    expect(manifest.custom.sha256).toBe(sha);
    expect(manifest.stock.version).toBe('HE 1.01');
    expect(manifest.stock.pages).toBe(39);
    expect(manifest.stock.expectedSha256Prefix).toBe('6e7a8ddb');
  });
});
