import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { STOCK_PACKET_SIZE, STOCK_PID, VID } from '../../hid/constants';
import type { HidTransport, InputReportListener } from '../../hid/queue';
import {
  DEFAULT_STOCK_IMPORT_SECTIONS,
  STOCK_COLS,
  STOCK_IMPORT_SECTIONS,
  STOCK_KEYS,
  STOCK_LAYERS,
  STOCK_ROWS,
  dumpStockBackup,
  encodeMacroBuffer,
  encodeRtBytes,
  expectedLightInfoReadback,
  formatHexRgb,
  importStockBackup,
  mmToRaw,
  parseAndValidateStockBackup,
  parseHexRgb,
  rawToMm,
  readBe16,
  rebootStockToBootloader,
  resetStockToFactory,
  stockKeyIndex,
  writeBe16,
  type StockBackupJson,
  type StockLightInfo,
  type StockRtEntry,
} from '../index';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REAL_FACTORY_BACKUP_PATH = path.resolve(
  __dirname,
  '../../../../backups/factory-2026-11-30.json',
);

// ---------------------------------------------------------------------------
// Realistic Stateful Mock Stock HE 1.01 (373B:1122, 32-byte packets) Keyboard
// ---------------------------------------------------------------------------

class MockStockKeyboard implements HidTransport {
  readonly packetSize = STOCK_PACKET_SIZE;
  readonly vendorId = VID;
  readonly productId = STOCK_PID;
  readonly productName = 'MAD60 HE V2';
  opened = false;

  readonly sentReports: Array<{ reportId: number; data: Uint8Array }> = [];
  readonly switchTypeSetCalls: Array<{ row: number; col: number; switchType: number }> = [];
  readonly keymapSetCalls: Array<{ layer: number; row: number; col: number; code: number }> = [];
  throwDisconnectOnReboot = false;

  heVersion: [number, number] = [0x01, 0x01];
  switchTypes: number[] = Array(STOCK_KEYS).fill(4);
  actuation: number[] = Array(STOCK_KEYS).fill(1.5);
  rt: StockRtEntry[] = Array.from({ length: STOCK_KEYS }, () => ({ on: true, press: 0.5, release: 0.5 }));
  deadzone = { top: 0.1, bottom: 0.1 };
  keymap: number[][] = Array.from({ length: STOCK_LAYERS }, () => Array(STOCK_KEYS).fill(0x0004));
  competitiveMode = false;
  falseTouch = false;
  features = { rgb_area: 0, wasd_swap: false, mac_mode: false, win_lock: false, nkro: true };
  lightInfo: StockLightInfo = { effect: 'solid', speed: 128, color: '#272727', brightness: 117 };
  customColors: string[][] = Array.from({ length: STOCK_ROWS }, () => Array(STOCK_COLS).fill('#102030'));
  macroBytes: Uint8Array = encodeMacroBuffer(Array.from({ length: 16 }, () => []));
  macroCount = 16;
  macroBufSize = 256;

  private switchSessionOpen = false;
  private listeners = new Set<InputReportListener>();

  async open(): Promise<void> {
    this.opened = true;
  }
  async close(): Promise<void> {
    this.opened = false;
  }
  addInputReportListener(listener: InputReportListener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private reply(pkt: Uint8Array): void {
    queueMicrotask(() => {
      for (const l of this.listeners) {
        l(0, pkt);
      }
    });
  }

  async sendReport(reportId: number, data: Uint8Array): Promise<void> {
    this.sentReports.push({ reportId, data: data.slice() });

    // Reboot / Factory reset (`96 96 96 98` / `96 96 96 97`)
    if (data[0] === 0x96 && data[1] === 0x96 && data[2] === 0x96) {
      if (this.throwDisconnectOnReboot) {
        throw Object.assign(new Error('The device was disconnected.'), { name: 'NetworkError' });
      }
      return;
    }

    const r = new Uint8Array(STOCK_PACKET_SIZE);
    const cmd = data[0];

    // Vendor 0x96 channel
    if ((cmd === 0x02 || cmd === 0x03) && data[1] === 0x96) {
      const isGet = cmd === 0x02;
      const sub = data[2];
      r[0] = cmd;
      r[1] = 0x96;
      r[2] = sub;

      if (sub === 0x00 && isGet) {
        r[5] = this.heVersion[0];
        r[6] = this.heVersion[1];
      } else if (sub === 0x0b) {
        if (isGet) {
          const [tHi, tLo] = writeBe16(mmToRaw(this.deadzone.top));
          const [bHi, bLo] = writeBe16(mmToRaw(this.deadzone.bottom));
          r[3] = tHi;
          r[4] = tLo;
          r[5] = bHi;
          r[6] = bLo;
        } else {
          this.deadzone = { top: rawToMm(readBe16(data, 3)), bottom: rawToMm(readBe16(data, 5)) };
        }
      } else if (sub === 0x0d) {
        const off = readBe16(data, 5);
        const n = data[7];
        if (isGet) {
          for (let i = 0; i < n && off + i < STOCK_KEYS; i++) {
            const [hi, lo] = writeBe16(mmToRaw(this.actuation[off + i]));
            r[8 + i * 2] = hi;
            r[9 + i * 2] = lo;
          }
        } else {
          for (let i = 0; i < n && off + i < STOCK_KEYS; i++) {
            this.actuation[off + i] = rawToMm(readBe16(data, 9 + i * 2));
          }
        }
      } else if (sub === 0x0e) {
        const off = readBe16(data, 5);
        const n = data[7];
        if (isGet) {
          for (let i = 0; i < n && off + i < STOCK_KEYS; i++) {
            r.set(encodeRtBytes(this.rt[off + i]), 8 + i * 5);
          }
        } else {
          for (let i = 0; i < n && off + i < STOCK_KEYS; i++) {
            const o = 9 + i * 5;
            this.rt[off + i] = {
              on: data[o] !== 0,
              release: rawToMm(readBe16(data, o + 1)),
              press: rawToMm(readBe16(data, o + 3)),
            };
          }
        }
      } else if (sub === 0x10) {
        const field = data[5];
        if (isGet && field === 4) {
          const off = readBe16(data, 6);
          const n = data[8];
          for (let i = 0; i < n && off + i < STOCK_KEYS; i++) {
            r[9 + i] = this.switchTypes[off + i];
          }
        } else if (isGet && field === 1) {
          this.switchSessionOpen = true;
        } else if (!isGet && field === 5) {
          const row = data[3];
          const col = data[4];
          const t = data[6];
          this.switchTypeSetCalls.push({ row, col, switchType: t });
          if (!this.switchSessionOpen) {
            r[7] = 0x02; // HE 1.01 refuses outside session
          } else {
            this.switchTypes[stockKeyIndex(row, col)] = t;
            r[7] = 0x00;
          }
        } else if (!isGet && field === 2) {
          this.switchSessionOpen = false;
        }
      } else if (sub === 0x11) {
        if (isGet) {
          r[3] = this.features.rgb_area;
          r[4] = this.features.wasd_swap ? 1 : 0;
          r[5] = this.features.mac_mode ? 1 : 0;
          r[6] = this.features.win_lock ? 1 : 0;
          r[7] = this.features.nkro ? 1 : 0;
        } else {
          this.features = {
            rgb_area: data[3],
            wasd_swap: data[4] !== 0,
            mac_mode: data[5] !== 0,
            win_lock: data[6] !== 0,
            nkro: data[7] !== 0,
          };
        }
      } else if (sub === 0x1d) {
        if (isGet) r[3] = this.falseTouch ? 1 : 0;
        else this.falseTouch = data[3] !== 0;
      } else if (sub === 0x1e) {
        if (isGet) r[3] = this.competitiveMode ? 1 : 0;
        else this.competitiveMode = data[3] !== 0;
      } else if (sub === 0x20) {
        // Empty key pair slots
        r[7] = 0;
      }
      this.reply(r);
      return;
    }

    // VIA commands
    r[0] = cmd;
    if (cmd === 0x12) {
      const off = readBe16(data, 1);
      const n = data[3];
      r[1] = data[1];
      r[2] = data[2];
      r[3] = n;
      const flat = new Uint8Array(STOCK_LAYERS * STOCK_KEYS * 2);
      let p = 0;
      for (const layer of this.keymap) {
        for (const kc of layer) {
          const [hi, lo] = writeBe16(kc);
          flat[p++] = hi;
          flat[p++] = lo;
        }
      }
      r.set(flat.subarray(off, off + n), 4);
    } else if (cmd === 0x05) {
      const layer = data[1];
      const row = data[2];
      const col = data[3];
      const code = readBe16(data, 4);
      this.keymapSetCalls.push({ layer, row, col, code });
      this.keymap[layer][stockKeyIndex(row, col)] = code;
    } else if (cmd === 0x08 && data[1] === 0x41) {
      r[1] = 0x41;
      const effectIds: Record<string, number> = { off: 0, custom: 1, solid: 2, breathing: 6 };
      r[2] = typeof this.lightInfo.effect === 'string' ? (effectIds[this.lightInfo.effect] ?? 2) : 2;
      r[4] = this.lightInfo.speed;
      const [cr, cg, cb] = parseHexRgb(this.lightInfo.color);
      r[5] = cr;
      r[6] = cg;
      r[7] = cb;
      r[8] = this.lightInfo.brightness;
    } else if (cmd === 0x07 && data[1] === 0x41) {
      const byId: Record<number, StockLightInfo['effect']> = { 0: 'off', 1: 'custom', 2: 'solid', 6: 'breathing' };
      const reqLi: StockLightInfo = {
        effect: byId[data[2]] ?? 'solid',
        speed: data[4],
        color: formatHexRgb(data[5], data[6], data[7]),
        brightness: data[8],
      };
      this.lightInfo = expectedLightInfoReadback(reqLi, this.lightInfo);
    } else if (cmd === 0x08 && data[1] === 0x45) {
      const row = data[2];
      const col = data[3];
      const n = data[4];
      r[1] = 0x45;
      r[2] = row;
      r[3] = col;
      r[4] = n;
      for (let i = 0; i < n && col + i < STOCK_COLS; i++) {
        const [cr, cg, cb] = parseHexRgb(this.customColors[row][col + i]);
        r[5 + 3 * i] = cr;
        r[6 + 3 * i] = cg;
        r[7 + 3 * i] = cb;
      }
    } else if (cmd === 0x07 && data[1] === 0x42) {
      const row = data[2];
      const col = data[3];
      const n = data[4];
      for (let i = 0; i < n && col + i < STOCK_COLS; i++) {
        this.customColors[row][col + i] = formatHexRgb(data[5 + 3 * i], data[6 + 3 * i], data[7 + 3 * i]);
      }
    } else if (cmd === 0x0c) {
      r[1] = this.macroCount;
    } else if (cmd === 0x0d) {
      const [hi, lo] = writeBe16(this.macroBufSize);
      r[1] = hi;
      r[2] = lo;
    } else if (cmd === 0x0e) {
      const off = readBe16(data, 1);
      const n = data[3];
      r[1] = data[1];
      r[2] = data[2];
      r[3] = n;
      r.set(this.macroBytes.subarray(off, off + n), 4);
    }
    this.reply(r);
  }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe('Stock HE 1.01 Backup Schema & Validation', () => {
  it('parses and validates the real desktop backup backups/factory-2026-11-30.json', () => {
    const raw = fs.readFileSync(REAL_FACTORY_BACKUP_PATH, 'utf8');
    const res = parseAndValidateStockBackup(raw);
    expect(res.ok).toBe(true);
    expect(res.errors).toEqual([]);
    expect(res.blockedSwitchTypeCount).toBe(0);
    expect(res.backup).not.toBeNull();
    expect(res.backup!.device).toBe('MAD60 HE V2');
    expect(res.backup!.he_version).toBe('1.01');
    expect(res.backup!.switch_types.length).toBe(STOCK_KEYS);
    expect(res.backup!.actuation.length).toBe(STOCK_KEYS);
    expect(res.backup!.rt.length).toBe(STOCK_KEYS);
    expect(res.backup!.keymap.length).toBe(4);
  });

  it('rejects corrupt JSON and wrong matrix lengths cleanly', () => {
    expect(parseAndValidateStockBackup('{not json').ok).toBe(false);
    const bad = parseAndValidateStockBackup({
      device: 'MAD60 HE V2',
      he_version: '1.01',
      switch_types: [4], // too short
      actuation: [1.5],
      rt: [],
      deadzone: { top: 0.1, bottom: 0.1 },
      keymap: [],
    });
    expect(bad.ok).toBe(false);
    expect(bad.errors.length).toBeGreaterThanOrEqual(3);
  });

  it('rejects malformed optional sections (lighting, macros, dks, tap_dance, key_pairs) before any flash write', () => {
    const raw = fs.readFileSync(REAL_FACTORY_BACKUP_PATH, 'utf8');
    const clone = () => JSON.parse(raw) as Record<string, unknown>;

    const badLightInfo = clone();
    badLightInfo.lighting = {
      light_info: { effect: 'nonexistent_fx', speed: 999, color: 'not-a-hex', brightness: -1 },
      custom_colors: {
        rows: Array.from({ length: STOCK_ROWS }, () => Array(STOCK_COLS).fill('#112233')),
      },
    };
    expect(parseAndValidateStockBackup(badLightInfo).ok).toBe(false);

    const badCustomColor = clone();
    badCustomColor.lighting = {
      light_info: { effect: 'solid', speed: 128, color: '#ffffff', brightness: 100 },
      custom_colors: {
        rows: Array.from({ length: STOCK_ROWS }, (_, r) =>
          Array.from({ length: STOCK_COLS }, (__, c) => (r === 1 && c === 2 ? 'zzzzzz' : '#112233')),
        ),
      },
    };
    expect(parseAndValidateStockBackup(badCustomColor).ok).toBe(false);

    const badMacros = clone();
    badMacros.macros = [[{ UnknownOp: 42 }]];
    expect(parseAndValidateStockBackup(badMacros).ok).toBe(false);

    const badDks = clone();
    badDks.dks = [[0, { bindings: [{ keycode: 4, status: 1 }] }]]; // must have 4 bindings
    expect(parseAndValidateStockBackup(badDks).ok).toBe(false);

    const badTapDance = clone();
    badTapDance.tap_dance = [[0, { tap: 4, hold: 'bad', timer_ms: 200 }]];
    expect(parseAndValidateStockBackup(badTapDance).ok).toBe(false);

    const badKeyPairs = clone();
    badKeyPairs.key_pairs = [
      {
        mode: 'invalid_mode',
        travel_mm: 1.0,
        follow_global: true,
        rapid_trigger: false,
        key1: [0, 0],
        key2: [0, 1],
        layer: 0,
      },
    ];
    expect(parseAndValidateStockBackup(badKeyPairs).ok).toBe(false);
  });

  it('distinguishes hardware-verified default sections from opt-in read-only-tested sections', () => {
    expect(DEFAULT_STOCK_IMPORT_SECTIONS).toEqual([
      'actuation',
      'rapidTrigger',
      'deadzone',
      'switchTypes',
      'backlight',
    ]);
    const optIn = STOCK_IMPORT_SECTIONS.filter((s) => !s.defaultSelected).map((s) => s.id);
    expect(optIn).toEqual(['keymap', 'macros', 'advancedKeys', 'switches']);
    for (const s of STOCK_IMPORT_SECTIONS) {
      expect(s.hardwareVerified).toBe(s.defaultSelected);
      expect(s.readBackVerified).toBe(s.defaultSelected);
    }
  });
});

describe('Stock HE 1.01 WebHID Client (373B:1122, 32-byte packets)', () => {
  it('dumps a live Stock HE 1.01 backup matching desktop JSON schema using exact 32B packets (no leading 0x00)', async () => {
    const kb = new MockStockKeyboard();
    kb.actuation[0] = 0.3;
    kb.switchTypes[0] = 5;
    kb.deadzone = { top: 0.12, bottom: 0.14 };

    const backup = await dumpStockBackup(kb);
    expect(backup.device).toBe('MAD60 HE V2');
    expect(backup.he_version).toBe('1.01');
    expect(backup.actuation[0]).toBeCloseTo(0.3, 2);
    expect(backup.switch_types[0]).toBe(5);
    expect(backup.deadzone).toEqual({ top: 0.12, bottom: 0.14 });
    expect(backup.keymap.length).toBe(4);
    expect(backup.lighting?.light_info.brightness).toBe(117);
    expect(backup.key_pairs?.length).toBe(20);

    // Every single WebHID packet is exact 32 bytes with reportId = 0 and no leading 0x00
    for (const r of kb.sentReports) {
      expect(r.reportId).toBe(0);
      expect(r.data.length).toBe(32);
      expect(r.data[0]).not.toBe(0x00);
    }

    // Round-trip validation passes
    const check = parseAndValidateStockBackup(JSON.stringify(backup));
    expect(check.ok).toBe(true);
  });

  it('sends exact 96 96 96 98 (bootloader) and 96 96 96 97 (factory reset) 32B frames and treats disconnect as expected', async () => {
    const kb = new MockStockKeyboard();
    kb.throwDisconnectOnReboot = true;

    await expect(rebootStockToBootloader(kb)).resolves.toBeUndefined();
    expect(kb.sentReports[0].reportId).toBe(0);
    expect(kb.sentReports[0].data.length).toBe(32);
    expect(Array.from(kb.sentReports[0].data.slice(0, 5))).toEqual([0x96, 0x96, 0x96, 0x98, 0x00]);

    await expect(resetStockToFactory(kb)).resolves.toBeUndefined();
    expect(kb.sentReports[1].reportId).toBe(0);
    expect(kb.sentReports[1].data.length).toBe(32);
    expect(Array.from(kb.sentReports[1].data.slice(0, 5))).toEqual([0x96, 0x96, 0x96, 0x97, 0x00]);
  });

  it('HARD-BLOCKS switch types 10 and 11 and ALWAYS preserves empty matrix slot (2,12) across all sections', async () => {
    const kb = new MockStockKeyboard();
    const emptyIdx = stockKeyIndex(2, 12); // flat index 40

    // Put unique live sentinel values into empty matrix slot (2,12) on the keyboard
    kb.switchTypes[emptyIdx] = 9;
    kb.actuation[emptyIdx] = 2.42;
    kb.rt[emptyIdx] = { on: false, press: 0.77, release: 0.88 };
    kb.customColors[2][12] = '#abcdef';
    kb.keymap[0][emptyIdx] = 0x1234;

    // Build a backup JSON attempting to write types 10 & 11 AND attempting to overwrite slot (2,12)
    const rawFactory = fs.readFileSync(REAL_FACTORY_BACKUP_PATH, 'utf8');
    const backup: StockBackupJson = JSON.parse(rawFactory);
    backup.switch_types[stockKeyIndex(0, 0)] = 5; // valid -> should apply
    backup.switch_types[stockKeyIndex(0, 1)] = 10; // BROKEN -> MUST BE BLOCKED
    backup.switch_types[stockKeyIndex(0, 2)] = 11; // BROKEN -> MUST BE BLOCKED
    backup.switch_types[emptyIdx] = 3; // empty slot (2,12) -> MUST BE PRESERVED as 9
    backup.actuation[stockKeyIndex(0, 0)] = 0.4; // valid physical key -> should apply
    backup.actuation[emptyIdx] = 0.1; // empty slot (2,12) -> MUST BE PRESERVED as 2.42
    backup.rt[stockKeyIndex(0, 0)] = { on: true, press: 0.15, release: 0.25 };
    backup.rt[emptyIdx] = { on: true, press: 0.02, release: 0.02 }; // MUST BE PRESERVED
    backup.deadzone = { top: 0.16, bottom: 0.18 };
    backup.lighting = {
      light_info: { effect: 'solid', speed: 100, color: '#ffffff', brightness: 120 },
      custom_colors: {
        rows: Array.from({ length: STOCK_ROWS }, () => Array(STOCK_COLS).fill('#ff0000')),
      },
    };
    backup.keymap[0][stockKeyIndex(0, 0)] = 0x0029;
    backup.keymap[0][stockKeyIndex(0, 1)] = 0x7c00; // blocked bootloader keycode -> MUST BE SKIPPED
    backup.keymap[0][emptyIdx] = 0x0005; // empty slot (2,12) -> MUST BE PRESERVED as 0x1234

    const result = await importStockBackup(
      kb,
      backup,
      ['switchTypes', 'actuation', 'rapidTrigger', 'deadzone', 'backlight', 'keymap'],
      undefined,
      { sleep: async () => {} },
    );

    expect(result.ok).toBe(true);
    expect(result.verifiedSections).toEqual([
      'switchTypes',
      'actuation',
      'rapidTrigger',
      'deadzone',
      'backlight',
    ]);

    // 1. Switch types 10 & 11 were HARD-BLOCKED and never sent over USB
    expect(result.blockedSwitchKeys).toEqual([
      { row: 0, col: 1, switchType: 10 },
      { row: 0, col: 2, switchType: 11 },
    ]);
    expect(kb.switchTypeSetCalls.some((c) => c.switchType === 10 || c.switchType === 11)).toBe(false);
    expect(kb.switchTypes[stockKeyIndex(0, 0)]).toBe(5);
    expect(kb.switchTypes[stockKeyIndex(0, 1)]).toBe(4); // untouched
    expect(kb.switchTypes[stockKeyIndex(0, 2)]).toBe(4); // untouched
    expect(result.warnings.some((w) => w.includes('Blocked switch type 10'))).toBe(true);
    expect(result.warnings.some((w) => w.includes('Blocked switch type 11'))).toBe(true);

    // 2. Empty matrix slot (2,12) was ALWAYS preserved across every single section!
    expect(kb.switchTypes[emptyIdx]).toBe(9);
    expect(kb.actuation[emptyIdx]).toBeCloseTo(2.42, 2);
    expect(kb.rt[emptyIdx]).toEqual({ on: false, press: 0.77, release: 0.88 });
    expect(kb.customColors[2][12]).toBe('#abcdef');
    expect(kb.keymap[0][emptyIdx]).toBe(0x1234);
    expect(kb.switchTypeSetCalls.some((c) => c.row === 2 && c.col === 12)).toBe(false);
    expect(kb.keymapSetCalls.some((c) => c.row === 2 && c.col === 12)).toBe(false);

    // 3. Valid physical keys were restored properly
    expect(kb.actuation[stockKeyIndex(0, 0)]).toBeCloseTo(0.4, 2);
    expect(kb.rt[stockKeyIndex(0, 0)]).toEqual({ on: true, press: 0.15, release: 0.25 });
    expect(kb.deadzone).toEqual({ top: 0.16, bottom: 0.18 });
    expect(kb.customColors[0][0]).toBe('#ff0000');

    // 4. Dangerous keycode 0x7C00 was blocked on keymap restore
    expect(kb.keymapSetCalls.some((c) => c.code === 0x7c00)).toBe(false);
  });

  it('blocks dangerous bootloader/wipe keycodes (0x7C00/0x7C03) across macros, DKS, and Tap-Dance', async () => {
    const kb = new MockStockKeyboard();
    const rawFactory = fs.readFileSync(REAL_FACTORY_BACKUP_PATH, 'utf8');
    const backup: StockBackupJson = JSON.parse(rawFactory);

    backup.macros = [
      [{ Tap: 0x04 }, { ExtTap: 0x7c00 }, { ExtDown: 0x7c03 }, { Tap: 0x05 }],
    ];
    backup.dks = [
      [
        0,
        {
          bindings: [
            { keycode: 0x7c00, status: 1 },
            { keycode: 0, status: 0 },
            { keycode: 0, status: 0 },
            { keycode: 0, status: 0 },
          ],
        },
      ],
      [
        1,
        {
          bindings: [
            { keycode: 0x0004, status: 1 },
            { keycode: 0, status: 0 },
            { keycode: 0, status: 0 },
            { keycode: 0, status: 0 },
          ],
        },
      ],
    ];
    backup.tap_dance = [
      [0, { tap: 0x7c03, hold: 0, timer_ms: 200 }],
      [1, { tap: 0x0004, hold: 0x7c00, timer_ms: 200 }],
      [2, { tap: 0x0004, hold: 0x0005, timer_ms: 150 }],
    ];

    const result = await importStockBackup(kb, backup, ['macros', 'advancedKeys'], undefined, {
      sleep: async () => {},
    });

    expect(result.ok).toBe(true);
    expect(result.warnings.some((w) => w.includes('0x7C00') && w.includes('macro M1'))).toBe(true);
    expect(result.warnings.some((w) => w.includes('0x7C03') && w.includes('macro M1'))).toBe(true);
    expect(result.warnings.some((w) => w.includes('0x7C00') && w.includes('DKS slot 0'))).toBe(true);
    expect(result.warnings.some((w) => w.includes('0x7C03') && w.includes('Tap-Dance slot 0'))).toBe(true);
    expect(result.warnings.some((w) => w.includes('0x7C00') && w.includes('Tap-Dance slot 1'))).toBe(true);

    // Ensure DKS slot 0 and Tap-Dance slots 0 & 1 were NEVER sent, while safe slots 1 & 2 WERE sent
    const dksWrites = kb.sentReports.filter((r) => r.data[0] === 0x03 && r.data[1] === 0x96 && r.data[2] === 0x0f);
    expect(dksWrites.map((r) => r.data[6])).toEqual([1]);

    const tdWrites = kb.sentReports.filter((r) => r.data[0] === 0xfe && r.data[1] === 0x0d && r.data[2] === 0x02);
    expect(tdWrites.map((r) => r.data[3])).toEqual([2]);

    // Ensure macro write buffer contains Tap(0x04) and Tap(0x05) with NO 0x7C00/0x7C03 bytes
    const macroWrites = kb.sentReports.filter((r) => r.data[0] === 0x0f);
    expect(macroWrites.length).toBeGreaterThan(0);
    const writtenMacroData = macroWrites[0].data.slice(4, 4 + macroWrites[0].data[3]);
    // 01 01 04 (Tap A), 01 01 05 (Tap B), 00 (end M1)
    expect(Array.from(writtenMacroData.slice(0, 7))).toEqual([0x01, 0x01, 0x04, 0x01, 0x01, 0x05, 0x00]);
  });
});
