/**
 * Lean Stock HE 1.01 (`373B:1122`, `0xFF60/0x0061`, 32-byte packets) WebHID client.
 *
 * Byte-for-byte parity with:
 * - `d:\Madlions\src\proto.rs`
 * - `d:\Madlions\src\device.rs`
 * - `d:\Madlions\src\backup.rs`
 * - `d:\Madlions\src\switches.rs`
 * - `d:\Madlions\src\features\{lighting,performance,keymap,advanced}.rs`
 *
 * Provides:
 * - `dumpStockBackup()` — 100% read-only live dump producing desktop-compatible `stock-default.json`
 * - `rebootStockToBootloader()` — sends `96 96 96 98` (immediate disconnect treated as expected)
 * - `resetStockToFactory()` — sends `96 96 96 97` (immediate disconnect treated as expected)
 * - `importStockBackup()` — selective restore with read-back verification for hardware-verified
 *   sections, HARD-BLOCKING broken switch types `10`/`11`, and ALWAYS preserving empty slot `(2,12)`.
 */

import { STOCK_PACKET_SIZE, STOCK_PID, VID } from '../hid/constants';
import { HidCommandQueue, type HidTransport } from '../hid/queue';
import {
  classifyAdvancedKeycode,
  decodeMacroBuffer,
  effectFromId,
  effectToId,
  encodeMacroBuffer,
  encodeRtBytes,
  expectedLightInfoReadback,
  formatHexRgb,
  isKnownWebLightingEffect,
  mmToRaw,
  pairModeFromId,
  pairModeToId,
  parseAndValidateStockBackup,
  parseHexRgb,
  parseRtBytes,
  rawToMm,
  readBe16,
  writeBe16,
} from './codec';
import {
  BLOCKED_STOCK_KEYCODES,
  BLOCKED_STOCK_SWITCH_TYPES,
  STOCK_COLS,
  STOCK_EMPTY_INDEX_SET,
  STOCK_KEYS,
  STOCK_LAYERS,
  STOCK_ROWS,
  VALID_WRITABLE_SWITCH_TYPES,
  isPhysicalStockSlot,
  stockKeyIndex,
  type StockBackupJson,
  type StockCustomColors,
  type StockDeadzone,
  type StockDks,
  type StockImportResult,
  type StockImportSectionId,
  type StockKeyPair,
  type StockKeyboardFeatures,
  type StockLightInfo,
  type StockLighting,
  type StockMacroAction,
  type StockProgress,
  type StockRtEntry,
  type StockTapDance,
} from './types';

// VIA & vendor 0x96 protocol constants (`src/proto.rs`)
const VIA_GET = 0x02;
const VIA_SET = 0x03;
const VIA_SET_KEYCODE = 0x05;
const VIA_LIGHT_SET = 0x07;
const VIA_LIGHT_GET = 0x08;
const VIA_MACRO_GET_COUNT = 0x0c;
const VIA_MACRO_GET_BUFFER_SIZE = 0x0d;
const VIA_MACRO_GET_BUFFER = 0x0e;
const VIA_MACRO_SET_BUFFER = 0x0f;
const VIA_KEYMAP_GET_BUFFER = 0x12;
const VIAL_PREFIX = 0xfe;
const VIAL_TAP_DANCE = 0x0d;
const TD_GET = 0x01;
const TD_SET = 0x02;

const CUSTOM_ID = 0x96;
const SUB_VERSION = 0x00;
const SUB_DEADZONE = 0x0b;
const SUB_BUF_ACTUATION = 0x0d;
const SUB_BUF_RT = 0x0e;
const SUB_DKS = 0x0f;
const SUB_SWITCH_TYPE = 0x10;
const SUB_FEATURE = 0x11;
const SUB_SAVE_CUSTOM_LIGHT = 0x12;
const SUB_FALSE_TOUCH = 0x1d;
const SUB_COMPETITIVE = 0x1e;
const SUB_RS = 0x20;

const CH_LIGHT_INFO = 0x41;
const CH_SET_CUSTOM_LIGHT = 0x42;
const CH_GET_CUSTOM_LIGHT = 0x45;
const CUSTOM_KEYS_PER_PACKET = 8;

const ST_START_CFG = 1;
const ST_SAVE_CFG = 2;
const ST_GET_BUFFER = 4;
const ST_SET_KEY = 5;

const FLASH_NORMAL = 0;
const FLASH_ERASE = 1;
const FLASH_WRITE = 2;

const VIA_CHUNK = 28;
const DKS_STATUS_MASK = 0x03ff;
const PAIR_SLOTS = 20;

/** Exact DuckBread IAP bootloader jump payload (`96 96 96 98`). */
export const STOCK_REBOOT_BOOTLOADER_CMD = new Uint8Array([0x96, 0x96, 0x96, 0x98]);
/** Exact DuckBread factory reset + wipe + NVIC_SystemReset payload (`96 96 96 97`). */
export const STOCK_FACTORY_RESET_CMD = new Uint8Array([0x96, 0x96, 0x96, 0x97]);

export interface StockClientOptions {
  /** Injectable sleep function for fast unit tests. */
  sleep?: (ms: number) => Promise<void>;
  /** HID command timeout in ms (defaults to `1500`). */
  timeoutMs?: number;
}

function defaultSleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function ensureStockQueue(target: HidTransport | HidCommandQueue): HidCommandQueue {
  const queue = target instanceof HidCommandQueue ? target : new HidCommandQueue(target);
  const t = queue.transport;
  if (t.vendorId !== VID || t.productId !== STOCK_PID) {
    const got = `${t.vendorId.toString(16).toUpperCase().padStart(4, '0')}:${t.productId
      .toString(16)
      .toUpperCase()
      .padStart(4, '0')}`;
    throw new Error(`Wrong USB device for Stock HE 1.01 client: got ${got}, expected 373B:1122`);
  }
  if (t.packetSize !== STOCK_PACKET_SIZE) {
    throw new Error(
      `Invalid Stock HE 1.01 transport packetSize ${t.packetSize} (expected ${STOCK_PACKET_SIZE} bytes)`,
    );
  }
  return queue;
}

async function stockXfer(
  queue: HidCommandQueue,
  req: number[],
  timeoutMs: number,
  label?: string,
): Promise<Uint8Array> {
  const headerLen = req.length >= 3 && req[1] === CUSTOM_ID ? 3 : 1;
  return await queue.transact(req, {
    timeoutMs,
    label,
    match: (reply) => {
      if (reply.length < STOCK_PACKET_SIZE) return false;
      for (let i = 0; i < headerLen; i++) {
        if (reply[i] !== (req[i] & 0xff)) return false;
      }
      return true;
    },
  });
}

async function stockCustom(
  queue: HidCommandQueue,
  get: boolean,
  sub: number,
  rest: number[],
  timeoutMs: number,
  label?: string,
): Promise<Uint8Array> {
  return await stockXfer(queue, [get ? VIA_GET : VIA_SET, CUSTOM_ID, sub, ...rest], timeoutMs, label);
}

async function bufferRead(
  queue: HidCommandQueue,
  sub: number,
  perPacket: number,
  width: number,
  timeoutMs: number,
): Promise<Uint8Array> {
  const out = new Uint8Array(STOCK_KEYS * width);
  let writeOff = 0;
  let off = 0;
  while (off < STOCK_KEYS) {
    const n = Math.min(perPacket, STOCK_KEYS - off);
    const [oHi, oLo] = writeBe16(off);
    const r = await stockCustom(queue, true, sub, [0, 0, oHi, oLo, n], timeoutMs, `bufferRead 0x${sub.toString(16)}`);
    const byteLen = n * width;
    out.set(r.subarray(8, 8 + byteLen), writeOff);
    writeOff += byteLen;
    off += n;
  }
  return out;
}

async function bufferWrite(
  queue: HidCommandQueue,
  sub: number,
  perPacket: number,
  width: number,
  data: Uint8Array,
  sleep: (ms: number) => Promise<void>,
  timeoutMs: number,
): Promise<void> {
  const chunkBytes = perPacket * width;
  const totalChunks = Math.ceil(data.length / chunkBytes);
  const last = totalChunks - 1;
  for (let i = 0; i < totalChunks; i++) {
    const start = i * chunkBytes;
    const chunk = data.subarray(start, Math.min(start + chunkBytes, data.length));
    const op = i === last ? FLASH_WRITE : i === 0 ? FLASH_ERASE : FLASH_NORMAL;
    const [oHi, oLo] = writeBe16(i * perPacket);
    const rest = [0, 0, oHi, oLo, perPacket, op, ...chunk];
    await stockCustom(queue, false, sub, rest, timeoutMs, `bufferWrite 0x${sub.toString(16)} #${i}`);
    if (i === 0 || i === last) {
      await sleep(200);
    }
  }
}

// ---------------------------------------------------------------------------
// Low-level Stock HE 1.01 read/write primitives
// ---------------------------------------------------------------------------

async function readHeVersion(queue: HidCommandQueue, timeoutMs: number): Promise<string> {
  const r = await stockCustom(queue, true, SUB_VERSION, [], timeoutMs, 'he_version');
  return `${r[5].toString(16)}.${r[6].toString(16).padStart(2, '0')}`;
}

async function readSwitchTypes(queue: HidCommandQueue, timeoutMs: number): Promise<number[]> {
  const out: number[] = [];
  let off = 0;
  while (off < STOCK_KEYS) {
    const n = Math.min(23, STOCK_KEYS - off);
    const [oHi, oLo] = writeBe16(off);
    const r = await stockCustom(
      queue,
      true,
      SUB_SWITCH_TYPE,
      [0, 0, ST_GET_BUFFER, oHi, oLo, n],
      timeoutMs,
      'get_switch_types',
    );
    for (let i = 0; i < n; i++) {
      out.push(r[9 + i]);
    }
    off += n;
  }
  return out;
}

async function writeSwitchTypesSession(
  queue: HidCommandQueue,
  changes: Array<readonly [number, number, number]>,
  timeoutMs: number,
): Promise<void> {
  if (changes.length === 0) return;
  await stockCustom(queue, true, SUB_SWITCH_TYPE, [0, 0, ST_START_CFG], timeoutMs, 'switch_type START_CFG');
  let firstErr: Error | null = null;
  try {
    for (const [row, col, switchType] of changes) {
      const r = await stockCustom(
        queue,
        false,
        SUB_SWITCH_TYPE,
        [row, col, ST_SET_KEY, switchType],
        timeoutMs,
        `switch_type SET (${row},${col})=${switchType}`,
      );
      if (r[7] !== 0 && !firstErr) {
        firstErr = new Error(
          `Keyboard refused switch type ${switchType} at (${row},${col}) (status 0x${r[7].toString(16).padStart(2, '0')})`,
        );
      }
    }
  } finally {
    // Always close the config session even after a refusal (`src/proto.rs` line 255).
    await stockCustom(queue, false, SUB_SWITCH_TYPE, [0, 0, ST_SAVE_CFG], timeoutMs, 'switch_type SAVE_CFG');
  }
  if (firstErr) {
    throw firstErr;
  }
}

async function readActuationAll(queue: HidCommandQueue, timeoutMs: number): Promise<number[]> {
  const raw = await bufferRead(queue, SUB_BUF_ACTUATION, 12, 2, timeoutMs);
  const out: number[] = [];
  for (let i = 0; i < STOCK_KEYS; i++) {
    out.push(rawToMm(readBe16(raw, i * 2)));
  }
  return out;
}

async function writeActuationAll(
  queue: HidCommandQueue,
  values: number[],
  sleep: (ms: number) => Promise<void>,
  timeoutMs: number,
): Promise<void> {
  const data = new Uint8Array(STOCK_KEYS * 2);
  for (let i = 0; i < STOCK_KEYS; i++) {
    const [hi, lo] = writeBe16(mmToRaw(values[i]));
    data[i * 2] = hi;
    data[i * 2 + 1] = lo;
  }
  await bufferWrite(queue, SUB_BUF_ACTUATION, 11, 2, data, sleep, timeoutMs);
}

async function readRtAll(queue: HidCommandQueue, timeoutMs: number): Promise<StockRtEntry[]> {
  const raw = await bufferRead(queue, SUB_BUF_RT, 4, 5, timeoutMs);
  const out: StockRtEntry[] = [];
  for (let i = 0; i < STOCK_KEYS; i++) {
    out.push(parseRtBytes(raw, i * 5));
  }
  return out;
}

async function writeRtAll(
  queue: HidCommandQueue,
  entries: StockRtEntry[],
  sleep: (ms: number) => Promise<void>,
  timeoutMs: number,
): Promise<void> {
  const data = new Uint8Array(STOCK_KEYS * 5);
  for (let i = 0; i < STOCK_KEYS; i++) {
    data.set(encodeRtBytes(entries[i]), i * 5);
  }
  await bufferWrite(queue, SUB_BUF_RT, 4, 5, data, sleep, timeoutMs);
}

async function readDeadzone(queue: HidCommandQueue, timeoutMs: number): Promise<StockDeadzone> {
  const r = await stockCustom(queue, true, SUB_DEADZONE, [], timeoutMs, 'get_deadzone');
  return {
    top: rawToMm(readBe16(r, 3)),
    bottom: rawToMm(readBe16(r, 5)),
  };
}

async function writeDeadzone(queue: HidCommandQueue, dz: StockDeadzone, timeoutMs: number): Promise<void> {
  const [tHi, tLo] = writeBe16(mmToRaw(dz.top));
  const [bHi, bLo] = writeBe16(mmToRaw(dz.bottom));
  await stockCustom(queue, false, SUB_DEADZONE, [tHi, tLo, bHi, bLo], timeoutMs, 'set_deadzone');
}

async function readKeymap(queue: HidCommandQueue, timeoutMs: number): Promise<number[][]> {
  const layerBytes = STOCK_KEYS * 2; // 140 bytes = 5 * 28
  const packetsPerLayer = layerBytes / VIA_CHUNK;
  const layers: number[][] = [];
  for (let l = 0; l < STOCK_LAYERS; l++) {
    const baseOff = l * layerBytes;
    const raw = new Uint8Array(layerBytes);
    for (let i = 0; i < packetsPerLayer; i++) {
      const off = baseOff + i * VIA_CHUNK;
      const [oHi, oLo] = writeBe16(off);
      const r = await stockXfer(queue, [VIA_KEYMAP_GET_BUFFER, oHi, oLo, VIA_CHUNK], timeoutMs, `keymap L${l}#${i}`);
      if (r[1] !== oHi || r[2] !== oLo) {
        throw new Error(`Keymap reply offset mismatch at byte ${off}`);
      }
      raw.set(r.subarray(4, 4 + VIA_CHUNK), i * VIA_CHUNK);
    }
    const keys: number[] = [];
    for (let k = 0; k < STOCK_KEYS; k++) {
      keys.push(readBe16(raw, k * 2));
    }
    layers.push(keys);
  }
  return layers;
}

async function readLightInfo(queue: HidCommandQueue, timeoutMs: number): Promise<StockLightInfo> {
  const r = await stockXfer(queue, [VIA_LIGHT_GET, CH_LIGHT_INFO], timeoutMs, 'get_light_info');
  return {
    effect: effectFromId(r[2]),
    speed: r[4],
    color: formatHexRgb(r[5], r[6], r[7]),
    brightness: r[8],
  };
}

async function writeLightInfo(queue: HidCommandQueue, li: StockLightInfo, timeoutMs: number): Promise<void> {
  if (!isKnownWebLightingEffect(li.effect)) {
    throw new Error(`Lighting effect ${JSON.stringify(li.effect)} is not supported for writes on Stock HE 1.01`);
  }
  if (li.brightness > 200) {
    throw new Error(`Lighting brightness ${li.brightness} exceeds HE 1.01 maximum 200`);
  }
  const [r, g, b] = parseHexRgb(li.color);
  await stockXfer(
    queue,
    [VIA_LIGHT_SET, CH_LIGHT_INFO, effectToId(li.effect), 0, li.speed & 0xff, r, g, b, li.brightness & 0xff],
    timeoutMs,
    'set_light_info',
  );
}

async function readCustomColors(queue: HidCommandQueue, timeoutMs: number): Promise<StockCustomColors> {
  const chunksPerRow = Math.ceil(STOCK_COLS / CUSTOM_KEYS_PER_PACKET);
  const rows: string[][] = [];
  for (let row = 0; row < STOCK_ROWS; row++) {
    const line: string[] = [];
    for (let chunk = 0; chunk < chunksPerRow; chunk++) {
      const col = chunk * CUSTOM_KEYS_PER_PACKET;
      const r = await stockXfer(
        queue,
        [VIA_LIGHT_GET, CH_GET_CUSTOM_LIGHT, row, col, CUSTOM_KEYS_PER_PACKET],
        timeoutMs,
        `get_custom_colors r${row}c${col}`,
      );
      const n = Math.min(r[4], CUSTOM_KEYS_PER_PACKET);
      const colsHere = Math.min(CUSTOM_KEYS_PER_PACKET, STOCK_COLS - col);
      for (let i = 0; i < colsHere; i++) {
        if (i < n) {
          line.push(formatHexRgb(r[5 + 3 * i], r[6 + 3 * i], r[7 + 3 * i]));
        } else {
          line.push('#000000');
        }
      }
    }
    rows.push(line);
  }
  return { rows };
}

async function writeCustomColors(queue: HidCommandQueue, colors: StockCustomColors, timeoutMs: number): Promise<void> {
  const chunksPerRow = Math.ceil(STOCK_COLS / CUSTOM_KEYS_PER_PACKET);
  for (let row = 0; row < STOCK_ROWS; row++) {
    const line = colors.rows[row];
    for (let chunk = 0; chunk < chunksPerRow; chunk++) {
      const col = chunk * CUSTOM_KEYS_PER_PACKET;
      const req = [VIA_LIGHT_SET, CH_SET_CUSTOM_LIGHT, row, col, CUSTOM_KEYS_PER_PACKET];
      for (let i = 0; i < CUSTOM_KEYS_PER_PACKET; i++) {
        if (col + i < STOCK_COLS) {
          const [r, g, b] = parseHexRgb(line[col + i]);
          req.push(r, g, b);
        } else {
          req.push(0, 0, 0);
        }
      }
      await stockXfer(queue, req, timeoutMs, `set_custom_colors r${row}c${col}`);
    }
  }
}

async function readFeatures(queue: HidCommandQueue, timeoutMs: number): Promise<StockKeyboardFeatures> {
  const r = await stockCustom(queue, true, SUB_FEATURE, [], timeoutMs, 'get_features');
  return {
    rgb_area: r[3],
    wasd_swap: r[4] !== 0,
    mac_mode: r[5] !== 0,
    win_lock: r[6] !== 0,
    nkro: r[7] !== 0,
  };
}

async function readMacros(queue: HidCommandQueue, timeoutMs: number): Promise<StockMacroAction[][]> {
  const count = (await stockXfer(queue, [VIA_MACRO_GET_COUNT], timeoutMs, 'macro_count'))[1];
  const size = readBe16(await stockXfer(queue, [VIA_MACRO_GET_BUFFER_SIZE], timeoutMs, 'macro_size'), 1);
  const chunks: number[] = [];
  let zeros = 0;
  let off = 0;
  while (off < size) {
    const reqN = Math.min(VIA_CHUNK, size - off);
    const [oHi, oLo] = writeBe16(off);
    const r = await stockXfer(queue, [VIA_MACRO_GET_BUFFER, oHi, oLo, reqN], timeoutMs, `macro_buf@${off}`);
    if (r[1] !== oHi || r[2] !== oLo) {
      throw new Error(`Macro buffer reply offset mismatch at ${off}`);
    }
    const n = Math.min(r[3], reqN);
    for (let i = 0; i < n; i++) {
      const b = r[4 + i];
      chunks.push(b);
      if (b === 0) zeros++;
    }
    if (zeros >= count) break;
    off += reqN;
  }
  return decodeMacroBuffer(new Uint8Array(chunks), count);
}

async function readDks(queue: HidCommandQueue, slot: number, timeoutMs: number): Promise<StockDks> {
  const r = await stockCustom(queue, true, SUB_DKS, [0, 0, 0x01, slot], timeoutMs, `get_dks ${slot}`);
  const bindings = [0, 1, 2, 3].map((i) => ({
    status: readBe16(r, 7 + 4 * i) & DKS_STATUS_MASK,
    keycode: readBe16(r, 9 + 4 * i),
  })) as StockDks['bindings'];
  return { bindings };
}

async function readTapDance(queue: HidCommandQueue, slot: number, timeoutMs: number): Promise<StockTapDance> {
  const r = await stockXfer(queue, [VIAL_PREFIX, VIAL_TAP_DANCE, TD_GET, slot], timeoutMs, `get_td ${slot}`);
  return {
    tap: readBe16(r, 4),
    hold: readBe16(r, 6),
    timer_ms: readBe16(r, 8),
  };
}

async function readKeyPair(queue: HidCommandQueue, slot: number, timeoutMs: number): Promise<StockKeyPair> {
  const r = await stockCustom(queue, true, SUB_RS, [0, 0, 0x01, slot, 0, slot], timeoutMs, `get_key_pair ${slot}`);
  return {
    mode: pairModeFromId(r[7]),
    travel_mm: rawToMm(readBe16(r, 9)),
    follow_global: r[11] !== 0,
    rapid_trigger: r[12] !== 0,
    key1: [r[13], r[14]],
    key2: [r[15], r[16]],
    layer: r[17],
  };
}

// ---------------------------------------------------------------------------
// Public Lean Stock HE 1.01 Client API
// ---------------------------------------------------------------------------

/**
 * 100% read-only live settings dump over WebHID producing `stock-default.json`
 * matching desktop `backups/*.json` schema (`src/backup.rs`).
 */
export async function dumpStockBackup(
  target: HidTransport | HidCommandQueue,
  onProgress?: (progress: StockProgress) => void,
  options: StockClientOptions = {},
): Promise<StockBackupJson> {
  const queue = ensureStockQueue(target);
  const timeoutMs = options.timeoutMs ?? 1500;
  const totalSteps = 12;
  let stepIdx = 0;

  const progress = (step: string) => {
    stepIdx++;
    onProgress?.({
      step,
      current: stepIdx,
      total: totalSteps,
      percent: Math.min(100, Math.round((stepIdx / totalSteps) * 100)),
    });
  };

  return await queue.withExclusiveLock(async () => {
    if (!queue.transport.opened) {
      await queue.transport.open();
    }

    progress('Reading HE firmware version…');
    const he_version = await readHeVersion(queue, timeoutMs);

    progress('Reading per-key switch types…');
    const switch_types = await readSwitchTypes(queue, timeoutMs);

    progress('Reading per-key actuation points…');
    const actuation = await readActuationAll(queue, timeoutMs);

    progress('Reading Rapid Trigger settings…');
    const rt = await readRtAll(queue, timeoutMs);

    progress('Reading top/bottom deadzone…');
    const deadzone = await readDeadzone(queue, timeoutMs);

    progress('Reading 4-layer VIA keymap…');
    const keymap = await readKeymap(queue, timeoutMs);

    progress('Reading competitive & false-touch switches…');
    const competitive_mode = (await stockCustom(queue, true, SUB_COMPETITIVE, [], timeoutMs, 'get_competitive'))[3] !== 0;
    const false_touch_prevention = (await stockCustom(queue, true, SUB_FALSE_TOUCH, [], timeoutMs, 'get_false_touch'))[3] !== 0;

    progress('Reading keyboard feature switches…');
    const features = await readFeatures(queue, timeoutMs);

    progress('Reading backlight & per-key custom RGB…');
    const lighting: StockLighting = {
      light_info: await readLightInfo(queue, timeoutMs),
      custom_colors: await readCustomColors(queue, timeoutMs),
    };

    progress('Reading onboard macros…');
    const macros = await readMacros(queue, timeoutMs);

    progress('Reading DKS & Tap-Dance slots…');
    const dksSlots = new Set<number>();
    const tdSlots = new Set<number>();
    for (const layer of keymap) {
      for (const code of layer) {
        const ref = classifyAdvancedKeycode(code);
        if (!ref) continue;
        if (ref.type === 'dks') dksSlots.add(ref.slot);
        else tdSlots.add(ref.slot);
      }
    }
    const dks: Array<[number, StockDks]> = [];
    for (const s of Array.from(dksSlots).sort((a, b) => a - b)) {
      dks.push([s, await readDks(queue, s, timeoutMs)]);
    }
    const tap_dance: Array<[number, StockTapDance]> = [];
    for (const s of Array.from(tdSlots).sort((a, b) => a - b)) {
      tap_dance.push([s, await readTapDance(queue, s, timeoutMs)]);
    }

    progress('Reading RS/SOCD key pairs…');
    const key_pairs: StockKeyPair[] = [];
    for (let s = 0; s < PAIR_SLOTS; s++) {
      key_pairs.push(await readKeyPair(queue, s, timeoutMs));
    }

    return {
      device: queue.transport.productName || 'MAD60 HE V2',
      he_version,
      switch_types,
      actuation,
      rt,
      deadzone,
      keymap,
      competitive_mode,
      false_touch_prevention,
      features,
      lighting,
      macros,
      dks,
      tap_dance,
      key_pairs,
    };
  });
}

/**
 * Command Stock HE 1.01 (`373B:1122`) to jump into DuckBread IAP bootloader (`373B:210D`).
 * Sends exact 32-byte frame `[0x96, 0x96, 0x96, 0x98, 0, ...]` (`reportId = 0`, NO leading `0x00`).
 * Treats immediate USB disconnect as expected & successful.
 */
export async function rebootStockToBootloader(target: HidTransport | HidCommandQueue): Promise<void> {
  const queue = ensureStockQueue(target);
  await queue.withExclusiveLock(async () => {
    await queue.sendNoReply(STOCK_REBOOT_BOOTLOADER_CMD, {
      ignoreDisconnectError: true,
      label: 'Stock HE 1.01 reboot to DuckBread IAP (96 96 96 98)',
    });
  });
}

/**
 * Command Stock HE 1.01 (`373B:1122`) to wipe QMK EEPROM + EasyFlash settings and perform
 * a clean factory reboot (`NVIC_SystemReset`).
 * Sends exact 32-byte frame `[0x96, 0x96, 0x96, 0x97, 0, ...]` (`reportId = 0`, NO leading `0x00`).
 * Treats immediate USB disconnect as expected & successful.
 */
export async function resetStockToFactory(target: HidTransport | HidCommandQueue): Promise<void> {
  const queue = ensureStockQueue(target);
  await queue.withExclusiveLock(async () => {
    await queue.sendNoReply(STOCK_FACTORY_RESET_CMD, {
      ignoreDisconnectError: true,
      label: 'Stock HE 1.01 factory reset (96 96 96 97)',
    });
  });
}

/**
 * Selectively restore a `stock-default.json` backup onto Stock HE 1.01 (`373B:1122`).
 *
 * Enforced safety invariants:
 * - Validates JSON schema before sending any write.
 * - HARD-BLOCKS broken switch types `10` and `11` (HE 1.01 NULL vtable dead-key bug),
 *   reporting and skipping those keys with explicit warnings.
 * - ALWAYS preserves empty matrix slot `(2,12)` (and all 8 other empty matrix positions)
 *   untouched across switch types, actuation, rapid trigger, custom lighting, and keymap.
 * - Performs read-back verification for all hardware-verified sections
 *   (`actuation`, `rapidTrigger`, `deadzone`, `switchTypes`, `backlight`).
 */
export async function importStockBackup(
  target: HidTransport | HidCommandQueue,
  json: string | StockBackupJson,
  selectedSections: ReadonlyArray<StockImportSectionId>,
  onProgress?: (progress: StockProgress) => void,
  options: StockClientOptions = {},
): Promise<StockImportResult> {
  const queue = ensureStockQueue(target);
  const sleep = options.sleep ?? defaultSleep;
  const timeoutMs = options.timeoutMs ?? 1500;

  const validation = parseAndValidateStockBackup(json);
  if (!validation.ok || !validation.backup) {
    return {
      ok: false,
      appliedSections: [],
      skippedSections: [...selectedSections],
      verifiedSections: [],
      warnings: [...validation.warnings],
      errors: [...validation.errors],
      blockedSwitchKeys: [],
    };
  }

  const backup = validation.backup;
  const selected = new Set<StockImportSectionId>(selectedSections);
  const appliedSections: StockImportSectionId[] = [];
  const skippedSections: StockImportSectionId[] = [];
  const verifiedSections: StockImportSectionId[] = [];
  const warnings: string[] = [...validation.warnings];
  const errors: string[] = [];
  const blockedSwitchKeys: Array<{ row: number; col: number; switchType: number }> = [];

  const totalSteps = Math.max(1, selected.size);
  let completedSteps = 0;
  const report = (step: string) => {
    completedSteps++;
    onProgress?.({
      step,
      current: Math.min(completedSteps, totalSteps),
      total: totalSteps,
      percent: Math.min(100, Math.round((completedSteps / totalSteps) * 100)),
    });
  };

  return await queue.withExclusiveLock(async () => {
    if (!queue.transport.opened) {
      await queue.transport.open();
    }

    // 0. If `switches` is selected AND competitive_mode is true, turn it ON before travel writes
    // so 0.01 mm RT values are allowed (`src/backup.rs` line 112).
    if (selected.has('switches') && backup.competitive_mode === true) {
      await stockCustom(queue, false, SUB_COMPETITIVE, [1], timeoutMs, 'enable competitive_mode');
    }

    // 1. Switch Types (hardware-verified, read-back verified, hard-blocks 10/11, preserves (2,12))
    if (selected.has('switchTypes')) {
      report('Restoring switch types (blocking types 10/11, preserving slot (2,12))…');
      const liveTypes = await readSwitchTypes(queue, timeoutMs);
      const changes: Array<readonly [number, number, number]> = [];
      const expected = [...liveTypes];

      for (let row = 0; row < STOCK_ROWS; row++) {
        for (let col = 0; col < STOCK_COLS; col++) {
          if (!isPhysicalStockSlot(row, col)) continue; // ALWAYS preserve (2,12) & all empty slots
          const idx = stockKeyIndex(row, col);
          const wanted = backup.switch_types[idx];
          if (BLOCKED_STOCK_SWITCH_TYPES.has(wanted)) {
            blockedSwitchKeys.push({ row, col, switchType: wanted });
            warnings.push(
              `Blocked switch type ${wanted} at (${row},${col}): HE 1.01 NULL vtable bug causes dead key — skipped.`,
            );
            continue;
          }
          if (!VALID_WRITABLE_SWITCH_TYPES.has(wanted)) {
            warnings.push(`Skipped unknown switch type ${wanted} at (${row},${col}).`);
            continue;
          }
          if (liveTypes[idx] !== wanted) {
            changes.push([row, col, wanted]);
            expected[idx] = wanted;
          }
        }
      }

      if (changes.length > 0) {
        await writeSwitchTypesSession(queue, changes, timeoutMs);
      }
      appliedSections.push('switchTypes');

      // Read-back verification
      const verifyTypes = await readSwitchTypes(queue, timeoutMs);
      const emptySlotIdx = stockKeyIndex(2, 12);
      let verifiedOk = verifyTypes[emptySlotIdx] === liveTypes[emptySlotIdx];
      for (const [row, col, wanted] of changes) {
        if (verifyTypes[stockKeyIndex(row, col)] !== wanted) {
          verifiedOk = false;
          errors.push(`Switch type read-back mismatch at (${row},${col}): expected ${wanted}, got ${verifyTypes[stockKeyIndex(row, col)]}`);
        }
      }
      if (verifiedOk) verifiedSections.push('switchTypes');
    }

    // 2. Actuation (hardware-verified, read-back verified, preserves empty slot (2,12))
    if (selected.has('actuation')) {
      report('Restoring actuation points (preserving slot (2,12))…');
      const liveAct = await readActuationAll(queue, timeoutMs);
      const mergedAct = liveAct.map((liveVal, idx) =>
        STOCK_EMPTY_INDEX_SET.has(idx) ? liveVal : backup.actuation[idx],
      );
      await writeActuationAll(queue, mergedAct, sleep, timeoutMs);
      appliedSections.push('actuation');

      const verifyAct = await readActuationAll(queue, timeoutMs);
      let verifiedOk = true;
      for (let i = 0; i < STOCK_KEYS; i++) {
        if (mmToRaw(verifyAct[i]) !== mmToRaw(mergedAct[i])) {
          verifiedOk = false;
          errors.push(
            `Actuation read-back mismatch at index ${i}: expected ${mergedAct[i].toFixed(2)} mm, got ${verifyAct[i].toFixed(2)} mm`,
          );
          break;
        }
      }
      if (verifiedOk) verifiedSections.push('actuation');
    }

    // 3. Rapid Trigger (hardware-verified, read-back verified, preserves empty slot (2,12))
    if (selected.has('rapidTrigger')) {
      report('Restoring Rapid Trigger settings (preserving slot (2,12))…');
      const liveRt = await readRtAll(queue, timeoutMs);
      const mergedRt = liveRt.map((liveVal, idx) =>
        STOCK_EMPTY_INDEX_SET.has(idx) ? liveVal : backup.rt[idx],
      );
      await writeRtAll(queue, mergedRt, sleep, timeoutMs);
      appliedSections.push('rapidTrigger');

      const verifyRt = await readRtAll(queue, timeoutMs);
      let verifiedOk = true;
      for (let i = 0; i < STOCK_KEYS; i++) {
        const a = verifyRt[i];
        const b = mergedRt[i];
        if (a.on !== b.on || mmToRaw(a.press) !== mmToRaw(b.press) || mmToRaw(a.release) !== mmToRaw(b.release)) {
          verifiedOk = false;
          errors.push(`Rapid Trigger read-back mismatch at index ${i}`);
          break;
        }
      }
      if (verifiedOk) verifiedSections.push('rapidTrigger');
    }

    // 4. Deadzone (hardware-verified, read-back verified)
    if (selected.has('deadzone')) {
      report('Restoring top/bottom deadzone…');
      await writeDeadzone(queue, backup.deadzone, timeoutMs);
      appliedSections.push('deadzone');

      const verifyDz = await readDeadzone(queue, timeoutMs);
      if (
        mmToRaw(verifyDz.top) === mmToRaw(backup.deadzone.top) &&
        mmToRaw(verifyDz.bottom) === mmToRaw(backup.deadzone.bottom)
      ) {
        verifiedSections.push('deadzone');
      } else {
        errors.push(
          `Deadzone read-back mismatch: expected ${backup.deadzone.top}/${backup.deadzone.bottom}, got ${verifyDz.top}/${verifyDz.bottom}`,
        );
      }
    }

    // 5. Backlight (hardware-verified, read-back verified, preserves empty slot (2,12) custom color)
    if (selected.has('backlight')) {
      if (!backup.lighting) {
        warnings.push('Backup JSON has no lighting section — skipped Backlight.');
        skippedSections.push('backlight');
      } else {
        report('Restoring backlight effect & custom per-key RGB…');
        const prevLight = await readLightInfo(queue, timeoutMs);
        const liveColors = await readCustomColors(queue, timeoutMs);
        const mergedColors: StockCustomColors = {
          rows: backup.lighting.custom_colors.rows.map((rowColors, r) =>
            rowColors.map((hex, c) => (isPhysicalStockSlot(r, c) ? hex : liveColors.rows[r][c])),
          ),
        };
        await writeLightInfo(queue, backup.lighting.light_info, timeoutMs);
        await sleep(50);
        await writeCustomColors(queue, mergedColors, timeoutMs);
        await sleep(50);
        await stockCustom(queue, false, SUB_SAVE_CUSTOM_LIGHT, [], timeoutMs, 'save_custom_colors');
        await sleep(100);
        await sleep(500);
        appliedSections.push('backlight');

        const verifyLight = await readLightInfo(queue, timeoutMs);
        const expectedLight = expectedLightInfoReadback(backup.lighting.light_info, prevLight);
        if (
          JSON.stringify(verifyLight.effect) === JSON.stringify(expectedLight.effect) &&
          verifyLight.speed === expectedLight.speed &&
          verifyLight.brightness === expectedLight.brightness
        ) {
          verifiedSections.push('backlight');
        } else {
          warnings.push(
            `Backlight read-back differed slightly (got effect=${JSON.stringify(verifyLight.effect)}, brightness=${verifyLight.brightness}).`,
          );
        }
      }
    }

    // 6. Feature switches (opt-in)
    if (selected.has('switches')) {
      report('Restoring feature switches & performance modes…');
      if (backup.competitive_mode === false) {
        await stockCustom(queue, false, SUB_COMPETITIVE, [0], timeoutMs, 'disable competitive_mode');
      }
      if (typeof backup.false_touch_prevention === 'boolean') {
        await stockCustom(
          queue,
          false,
          SUB_FALSE_TOUCH,
          [backup.false_touch_prevention ? 1 : 0],
          timeoutMs,
          'set false_touch_prevention',
        );
      }
      if (backup.features) {
        const f = backup.features;
        await stockCustom(
          queue,
          false,
          SUB_FEATURE,
          [f.rgb_area & 0xff, f.wasd_swap ? 1 : 0, f.mac_mode ? 1 : 0, f.win_lock ? 1 : 0, f.nkro ? 1 : 0],
          timeoutMs,
          'set features',
        );
      }
      appliedSections.push('switches');
    }

    // 7. Macros (opt-in; blocks 0x7C00/0x7C03 in ExtTap/ExtDown/ExtUp)
    if (selected.has('macros')) {
      if (!backup.macros) {
        warnings.push('Backup JSON has no macros section — skipped Macros.');
        skippedSections.push('macros');
      } else {
        report('Restoring onboard macros…');
        const count = (await stockXfer(queue, [VIA_MACRO_GET_COUNT], timeoutMs, 'macro_count'))[1];
        const size = readBe16(await stockXfer(queue, [VIA_MACRO_GET_BUFFER_SIZE], timeoutMs, 'macro_size'), 1);
        const allMacros: StockMacroAction[][] = [];
        for (let i = 0; i < count; i++) {
          const rawSlot = backup.macros[i] ?? [];
          const safeSlot: StockMacroAction[] = [];
          for (const action of rawSlot) {
            const extCode =
              'ExtTap' in action
                ? action.ExtTap
                : 'ExtDown' in action
                  ? action.ExtDown
                  : 'ExtUp' in action
                    ? action.ExtUp
                    : null;
            if (extCode !== null && BLOCKED_STOCK_KEYCODES.has(extCode)) {
              warnings.push(
                `Blocked dangerous keycode 0x${extCode.toString(16).toUpperCase().padStart(4, '0')} in macro M${i + 1} — skipped.`,
              );
              continue;
            }
            safeSlot.push(action);
          }
          allMacros.push(safeSlot);
        }
        const bytes = encodeMacroBuffer(allMacros);
        if (bytes.length > size) {
          errors.push(`Macros require ${bytes.length} bytes, exceeding keyboard buffer size ${size}`);
        } else {
          for (let off = 0; off < bytes.length; off += VIA_CHUNK) {
            const chunk = bytes.subarray(off, Math.min(off + VIA_CHUNK, bytes.length));
            const [oHi, oLo] = writeBe16(off);
            await stockXfer(queue, [VIA_MACRO_SET_BUFFER, oHi, oLo, chunk.length, ...chunk], timeoutMs, `set_macro@${off}`);
          }
          appliedSections.push('macros');
        }
      }
    }

    // 8. Advanced Keys (opt-in: DKS, Tap-Dance, Key Pairs; blocks 0x7C00/0x7C03)
    if (selected.has('advancedKeys')) {
      report('Restoring DKS, Tap-Dance, and RS/SOCD key pairs…');
      if (backup.dks) {
        for (const [slot, d] of backup.dks) {
          const blockedBinding = d.bindings.find((b) => BLOCKED_STOCK_KEYCODES.has(b.keycode));
          if (blockedBinding) {
            warnings.push(
              `Blocked dangerous keycode 0x${blockedBinding.keycode.toString(16).toUpperCase().padStart(4, '0')} in DKS slot ${slot} — skipped.`,
            );
            continue;
          }
          const rest = [0, 0, 0x03, slot & 0xff];
          for (const b of d.bindings) {
            const [sHi, sLo] = writeBe16(b.status & DKS_STATUS_MASK);
            const [kHi, kLo] = writeBe16(b.keycode);
            rest.push(sHi, sLo, kHi, kLo);
          }
          await stockCustom(queue, false, SUB_DKS, rest, timeoutMs, `set_dks ${slot}`);
        }
      }
      if (backup.tap_dance) {
        for (const [slot, td] of backup.tap_dance) {
          if (BLOCKED_STOCK_KEYCODES.has(td.tap) || BLOCKED_STOCK_KEYCODES.has(td.hold)) {
            const badCode = BLOCKED_STOCK_KEYCODES.has(td.tap) ? td.tap : td.hold;
            warnings.push(
              `Blocked dangerous keycode 0x${badCode.toString(16).toUpperCase().padStart(4, '0')} in Tap-Dance slot ${slot} — skipped.`,
            );
            continue;
          }
          const [tHi, tLo] = writeBe16(td.tap);
          const [hHi, hLo] = writeBe16(td.hold);
          const [mHi, mLo] = writeBe16(td.timer_ms);
          await stockXfer(
            queue,
            [VIAL_PREFIX, VIAL_TAP_DANCE, TD_SET, slot & 0xff, tHi, tLo, hHi, hLo, mHi, mLo],
            timeoutMs,
            `set_td ${slot}`,
          );
        }
      }
      if (backup.key_pairs) {
        for (let slot = 0; slot < Math.min(backup.key_pairs.length, PAIR_SLOTS); slot++) {
          const p = backup.key_pairs[slot];
          if (p.mode === 'oks') {
            warnings.push(`Skipped unsupported OKS mode in key-pair slot ${slot}.`);
            continue;
          }
          const [tHi, tLo] = writeBe16(mmToRaw(p.travel_mm));
          await stockCustom(
            queue,
            false,
            SUB_RS,
            [
              0,
              0,
              0x03,
              slot,
              pairModeToId(p.mode),
              slot,
              tHi,
              tLo,
              p.follow_global ? 1 : 0,
              p.rapid_trigger ? 1 : 0,
              p.key1[0],
              p.key1[1],
              p.key2[0],
              p.key2[1],
              p.layer,
            ],
            timeoutMs,
            `set_key_pair ${slot}`,
          );
        }
      }
      appliedSections.push('advancedKeys');
    }

    // 9. Keymap (opt-in, skips empty slots incl. (2,12), blocks 0x7C00/0x7C03)
    if (selected.has('keymap')) {
      report('Restoring 4-layer VIA keymap (preserving slot (2,12))…');
      const liveKeymap = await readKeymap(queue, timeoutMs);
      for (let l = 0; l < Math.min(backup.keymap.length, STOCK_LAYERS); l++) {
        for (let row = 0; row < STOCK_ROWS; row++) {
          for (let col = 0; col < STOCK_COLS; col++) {
            if (!isPhysicalStockSlot(row, col)) continue; // ALWAYS preserve (2,12) & all empty slots
            const idx = stockKeyIndex(row, col);
            const code = backup.keymap[l][idx];
            if (BLOCKED_STOCK_KEYCODES.has(code)) {
              warnings.push(
                `Blocked dangerous keycode 0x${code.toString(16).toUpperCase().padStart(4, '0')} at L${l} (${row},${col}) — skipped.`,
              );
              continue;
            }
            if (liveKeymap[l][idx] !== code) {
              const [cHi, cLo] = writeBe16(code);
              await stockXfer(queue, [VIA_SET_KEYCODE, l, row, col, cHi, cLo], timeoutMs, `set_key L${l}(${row},${col})`);
            }
          }
        }
      }
      appliedSections.push('keymap');
    }

    return {
      ok: errors.length === 0,
      appliedSections,
      skippedSections,
      verifiedSections,
      warnings,
      errors,
      blockedSwitchKeys,
    };
  });
}
