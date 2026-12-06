import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { BOOT_PID, BOOT_VID, IAP_PACKET_SIZE } from '../../hid/constants';
import type { BatteryCheckResult, WakeLockGuard } from '../../hid/guards';
import type { HidTransport, InputReportListener } from '../../hid/queue';
import {
  APP_BASE,
  APP_MAX_LEN_CUSTOM,
  APP_MAX_LEN_STOCK,
  CHECKSUM_SEED,
  CHUNK_SIZE,
  IAP_BOOT_PID,
  IAP_BOOT_VID,
  IAP_ERASE_MS_PER_PAGE,
  IAP_NORMAL_PID,
  IAP_NORMAL_VID,
  IAP_SETTLE_MS,
  PAGE_SIZE,
  THUMB_INFINITE_LOOP,
  computeIapOrCheck,
  countIapChunks,
  crc32Ieee,
  flashFirmwareIap,
  verifyFirmwareImage,
  type IapFlashProgress,
} from '../index';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REAL_CUSTOM_BIN_PATH = path.resolve(
  __dirname,
  '../../../../firmware/builds/mad60he-v2-stage4-rgb-iap.bin',
);
const EXPECTED_REAL_SHA256 = 'A4F9CFDE390142CEF8394AC6228D01DF3F9986EA5C77D28C7E9427F338C88583';

// ---------------------------------------------------------------------------
// Synthetic IAP container builder (matches `src/iap.rs::tests::pack_iap_container`)
// ---------------------------------------------------------------------------

interface PackOverrides {
  normalVid?: number;
  normalPid?: number;
  bootVid?: number;
  bootPid?: number;
  verMajor?: number;
  verMinor?: number;
  checksumXor?: number;
}

function writeU16BE(buf: Uint8Array, off: number, val: number): void {
  buf[off] = (val >>> 8) & 0xff;
  buf[off + 1] = val & 0xff;
}

function writeU32BE(buf: Uint8Array, off: number, val: number): void {
  buf[off] = (val >>> 24) & 0xff;
  buf[off + 1] = (val >>> 16) & 0xff;
  buf[off + 2] = (val >>> 8) & 0xff;
  buf[off + 3] = val & 0xff;
}

function writeU16LE(buf: Uint8Array, off: number, val: number): void {
  buf[off] = val & 0xff;
  buf[off + 1] = (val >>> 8) & 0xff;
}

function writeU32LE(buf: Uint8Array, off: number, val: number): void {
  buf[off] = val & 0xff;
  buf[off + 1] = (val >>> 8) & 0xff;
  buf[off + 2] = (val >>> 16) & 0xff;
  buf[off + 3] = (val >>> 24) & 0xff;
}

function packIapContainer(payload: Uint8Array, overrides: PackOverrides = {}): Uint8Array {
  const out = new Uint8Array(payload.length + 18);
  writeU16BE(out, 0, overrides.normalVid ?? IAP_NORMAL_VID);
  writeU16BE(out, 2, overrides.normalPid ?? IAP_NORMAL_PID);
  writeU16BE(out, 4, overrides.bootVid ?? IAP_BOOT_VID);
  writeU16BE(out, 6, overrides.bootPid ?? IAP_BOOT_PID);
  out[8] = overrides.verMajor ?? 2;
  out[9] = overrides.verMinor ?? 9;
  writeU32BE(out, 10, payload.length);
  out.set(payload, 14);
  let sum = 0;
  for (let i = 0; i < payload.length; i++) {
    sum = (sum + payload[i]) >>> 0;
  }
  const cksum = ((CHECKSUM_SEED - sum) ^ (overrides.checksumXor ?? 0)) >>> 0;
  writeU32BE(out, out.length - 4, cksum);
  return out;
}

function makeSyntheticCustomPayload(opts: {
  length?: number;
  msp?: number;
  reset?: number;
  nmiLoop?: boolean;
  hardFaultLoop?: boolean;
  corruptCrc?: boolean;
  omitMd60?: boolean;
} = {}): Uint8Array {
  const len = opts.length ?? 4096;
  const payload = new Uint8Array(len);
  writeU32LE(payload, 0, opts.msp ?? 0x20017ff0);
  writeU32LE(payload, 4, opts.reset ?? APP_BASE + 0x201);
  for (let i = 2; i < 7; i++) {
    const addr = (APP_BASE + 0x220 + i * 4 + 1) >>> 0;
    writeU32LE(payload, i * 4, addr);
  }
  if (opts.nmiLoop) {
    // NMI is vector index 2 -> offset 0x220 + 8 = 0x228
    writeU16LE(payload, 0x228, THUMB_INFINITE_LOOP);
  }
  if (opts.hardFaultLoop) {
    // HardFault is vector index 3 -> offset 0x220 + 12 = 0x22C
    writeU16LE(payload, 0x22c, THUMB_INFINITE_LOOP);
  }
  if (!opts.omitMd60) {
    payload[0x1e0] = 0x4d; // 'M'
    payload[0x1e1] = 0x44; // 'D'
    payload[0x1e2] = 0x36; // '6'
    payload[0x1e3] = 0x30; // '0'
    const crc = (crc32Ieee(payload) ^ (opts.corruptCrc ? 1 : 0)) >>> 0;
    writeU32LE(payload, 0x1e4, payload.length);
    writeU32LE(payload, 0x1e8, crc);
  }
  return payload;
}

function makeSyntheticStockPayload(length = 4096): Uint8Array {
  const payload = new Uint8Array(length);
  writeU32LE(payload, 0, 0x20018000);
  writeU32LE(payload, 4, APP_BASE + 0x201);
  for (let i = 2; i < 7; i++) {
    writeU32LE(payload, i * 4, (APP_BASE + 0x900 + i * 4 + 1) >>> 0);
  }
  return payload;
}

// ---------------------------------------------------------------------------
// Mock DuckBread IAP HidTransport
// ---------------------------------------------------------------------------

interface MockIapOptions {
  /** Corrupt reply[63] on this 1-based AA 03 chunk index. */
  corruptAckAtChunk?: number;
  /** Error to throw when AA 96 Reboot packet is sent. */
  rebootError?: Error;
  /** Vendor/product ID override for negative tests. */
  vendorId?: number;
  productId?: number;
}

class MockIapTransport implements HidTransport {
  readonly packetSize = IAP_PACKET_SIZE;
  readonly vendorId: number;
  readonly productId: number;
  readonly productName = 'DuckBread IAP Bootloader';
  opened = false;
  readonly sentReports: Array<{ reportId: number; data: Uint8Array }> = [];
  private listeners = new Set<InputReportListener>();
  private writeChunkCount = 0;
  private opts: MockIapOptions;

  constructor(opts: MockIapOptions = {}) {
    this.opts = opts;
    this.vendorId = opts.vendorId ?? BOOT_VID;
    this.productId = opts.productId ?? BOOT_PID;
  }

  async open(): Promise<void> {
    this.opened = true;
  }

  async close(): Promise<void> {
    this.opened = false;
  }

  addInputReportListener(listener: InputReportListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emitReply(reply: Uint8Array): void {
    for (const l of this.listeners) {
      l(0, reply);
    }
  }

  async sendReport(reportId: number, data: Uint8Array): Promise<void> {
    this.sentReports.push({ reportId, data: data.slice() });

    const cmd = data[1];
    if (data[0] !== 0xaa) {
      throw new Error(`Unexpected non-IAP packet header 0x${data[0].toString(16)}`);
    }

    if (cmd === 0x01 || cmd === 0x02) {
      const reply = new Uint8Array(64);
      reply[0] = 0xaa;
      reply[1] = cmd;
      reply[63] = data[63];
      queueMicrotask(() => this.emitReply(reply));
      return;
    }

    if (cmd === 0x03) {
      this.writeChunkCount++;
      const reply = new Uint8Array(64);
      reply[0] = 0xaa;
      reply[1] = 0x03;
      reply[63] =
        this.opts.corruptAckAtChunk === this.writeChunkCount
          ? (data[63] ^ 0xff) & 0xff
          : data[63];
      queueMicrotask(() => this.emitReply(reply));
      return;
    }

    if (cmd === 0x96) {
      if (this.opts.rebootError) {
        throw this.opts.rebootError;
      }
      return;
    }
  }
}

function makeMockGuards(batteryOverride?: BatteryCheckResult) {
  let wakeAcquired = false;
  let wakeReleased = false;
  let beforeUnloadEnabled = false;
  let beforeUnloadReleased = false;

  const acquireWakeLock = async (): Promise<WakeLockGuard> => {
    wakeAcquired = true;
    return {
      get active() {
        return wakeAcquired && !wakeReleased;
      },
      get acquired() {
        return wakeAcquired && !wakeReleased;
      },
      async release() {
        wakeReleased = true;
      },
    };
  };

  const enableBeforeUnloadLock = () => {
    beforeUnloadEnabled = true;
    return () => {
      beforeUnloadReleased = true;
    };
  };

  const checkBattery = async (): Promise<BatteryCheckResult> =>
    batteryOverride ?? {
      ok: true,
      status: 'ac',
      level: 1,
      charging: true,
      message: 'AC power connected (100%)',
    };

  return {
    acquireWakeLock,
    enableBeforeUnloadLock,
    checkBattery,
    get state() {
      return { wakeAcquired, wakeReleased, beforeUnloadEnabled, beforeUnloadReleased };
    },
  };
}

// ---------------------------------------------------------------------------
// 1. Offline Verifier Tests (Real Firmware + Synthetic Corrupt/V1 Images)
// ---------------------------------------------------------------------------

describe('IAP Firmware Verifier', () => {
  it('passes real repo firmware mad60he-v2-stage4-rgb-iap.bin with exact size, pages, CRC32, and SHA-256', async () => {
    const raw = fs.readFileSync(REAL_CUSTOM_BIN_PATH);
    const bytes = new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength);

    const res = await verifyFirmwareImage(bytes, {
      expectedKind: 'custom',
      expectedSha256: EXPECTED_REAL_SHA256,
    });

    expect(res.ok).toBe(true);
    expect(res.kind).toBe('custom');
    expect(res.errors).toEqual([]);
    expect(res.info.size).toBe(53230);
    expect(res.info.payloadSize).toBe(53212);
    expect(res.info.pageCount).toBe(26);
    expect(res.info.loadAddress).toBe(APP_BASE);
    expect(res.info.normalVidPid).toBe('373B:1122');
    expect(res.info.bootVidPid).toBe('373B:210D');
    expect(res.info.versionTag).toBe('2.12');
    expect(res.info.page0Crc32).not.toBeNull();
    expect(res.info.crc32).toBe(res.info.page0Crc32);
    expect(res.info.sha256).toBe(EXPECTED_REAL_SHA256);
    expect(res.info.checksum).toBe(res.info.expectedChecksum);
  });

  it('rejects real firmware if expectedSha256 pin does not match', async () => {
    const raw = fs.readFileSync(REAL_CUSTOM_BIN_PATH);
    const res = await verifyFirmwareImage(new Uint8Array(raw), {
      expectedSha256: '0000000000000000000000000000000000000000000000000000000000000000',
    });
    expect(res.ok).toBe(false);
    expect(res.errors.some((e) => e.includes('SHA-256 mismatch'))).toBe(true);
  });

  it('passes valid synthetic custom and stock images', async () => {
    const customBin = packIapContainer(makeSyntheticCustomPayload());
    const customRes = await verifyFirmwareImage(customBin);
    expect(customRes.ok).toBe(true);
    expect(customRes.kind).toBe('custom');
    expect(customRes.info.pageCount).toBe(2);
    expect(customRes.info.page0Crc32).not.toBeNull();

    const stockBin = packIapContainer(makeSyntheticStockPayload(), { verMajor: 1, verMinor: 1 });
    const stockRes = await verifyFirmwareImage(stockBin);
    expect(stockRes.ok).toBe(true);
    expect(stockRes.kind).toBe('stock');
    expect(stockRes.info.versionTag).toBe('1.01');
    expect(stockRes.info.page0Crc32).toBeNull();
  });

  it('hard-rejects MAD60 HE V1 VID:PID (373B:1053..105D)', async () => {
    for (const pid of [0x1053, 0x1058, 0x105d]) {
      const bin = packIapContainer(makeSyntheticCustomPayload(), { normalPid: pid });
      const res = await verifyFirmwareImage(bin);
      expect(res.ok).toBe(false);
      expect(res.errors.some((e) => e.includes('MAD60 HE V1'))).toBe(true);
    }
  });

  it('rejects truncated files (both <18 B and mid-payload)', async () => {
    const tiny = await verifyFirmwareImage(new Uint8Array(10));
    expect(tiny.ok).toBe(false);
    expect(tiny.errors.some((e) => e.includes('too small'))).toBe(true);

    const valid = packIapContainer(makeSyntheticCustomPayload());
    const truncated = valid.slice(0, valid.length - 100);
    const res = await verifyFirmwareImage(truncated);
    expect(res.ok).toBe(false);
    expect(res.errors.some((e) => e.includes('Length mismatch'))).toBe(true);
  });

  it('rejects wrong load base 0x08000000 (both option override and vector table pointing into bootloader)', async () => {
    const valid = packIapContainer(makeSyntheticCustomPayload());
    const optRes = await verifyFirmwareImage(valid, { loadAddress: 0x08000000 });
    expect(optRes.ok).toBe(false);
    expect(optRes.errors.some((e) => e.includes('0x08000000') && e.includes('bootloader'))).toBe(true);

    const bootVecBin = packIapContainer(
      makeSyntheticCustomPayload({ reset: 0x08000201 }),
    );
    const vecRes = await verifyFirmwareImage(bootVecBin);
    expect(vecRes.ok).toBe(false);
    expect(vecRes.errors.some((e) => e.includes('Reset_Handler') && e.includes('bootloader'))).toBe(true);
  });

  it('rejects bad header/container checksum', async () => {
    const bin = packIapContainer(makeSyntheticCustomPayload(), { checksumXor: 1 });
    const res = await verifyFirmwareImage(bin);
    expect(res.ok).toBe(false);
    expect(res.errors.some((e) => e.includes('Checksum mismatch'))).toBe(true);
  });

  it('rejects bad MSP outside 96 KB SRAM or unaligned', async () => {
    for (const badMsp of [0x1fff0000, 0x20018000, 0x20020000, 0x20017ff4]) {
      const bin = packIapContainer(makeSyntheticCustomPayload({ msp: badMsp }));
      const res = await verifyFirmwareImage(bin, { expectedKind: 'custom' });
      expect(res.ok).toBe(false);
      expect(res.errors.some((e) => e.includes('Invalid initial MSP'))).toBe(true);
    }
  });

  it('rejects even (non-Thumb) reset vector', async () => {
    const bin = packIapContainer(makeSyntheticCustomPayload({ reset: APP_BASE + 0x200 }));
    const res = await verifyFirmwareImage(bin);
    expect(res.ok).toBe(false);
    expect(res.errors.some((e) => e.includes('Reset_Handler') && e.includes('non-Thumb'))).toBe(true);
  });

  it('rejects Page-0 `b .` (0xE7FE) infinite loop in NMI and HardFault handlers', async () => {
    const nmiBin = packIapContainer(makeSyntheticCustomPayload({ nmiLoop: true }));
    const nmiRes = await verifyFirmwareImage(nmiBin, { expectedKind: 'custom' });
    expect(nmiRes.ok).toBe(false);
    expect(nmiRes.errors.some((e) => e.includes('NMI_Handler') && e.includes('0xE7FE'))).toBe(true);

    const hfBin = packIapContainer(makeSyntheticCustomPayload({ hardFaultLoop: true }));
    const hfRes = await verifyFirmwareImage(hfBin, { expectedKind: 'custom' });
    expect(hfRes.ok).toBe(false);
    expect(hfRes.errors.some((e) => e.includes('HardFault_Handler') && e.includes('0xE7FE'))).toBe(true);
  });

  it('rejects corrupt Page-0 MD60 self-CRC32', async () => {
    const bin = packIapContainer(makeSyntheticCustomPayload({ corruptCrc: true }));
    const res = await verifyFirmwareImage(bin, { expectedKind: 'custom' });
    expect(res.ok).toBe(false);
    expect(res.errors.some((e) => e.includes('MD60 Page-0 self-CRC32 mismatch'))).toBe(true);
  });

  it('rejects oversized custom (>120 KB) and stock (>176 KB) payloads', async () => {
    const oversizedCustom = packIapContainer(
      makeSyntheticCustomPayload({ length: APP_MAX_LEN_CUSTOM + 16 }),
    );
    const customRes = await verifyFirmwareImage(oversizedCustom, { expectedKind: 'custom' });
    expect(customRes.ok).toBe(false);
    expect(customRes.errors.some((e) => e.includes('outside safe custom bounds'))).toBe(true);

    const oversizedStock = packIapContainer(makeSyntheticStockPayload(APP_MAX_LEN_STOCK + 16));
    const stockRes = await verifyFirmwareImage(oversizedStock, { expectedKind: 'stock' });
    expect(stockRes.ok).toBe(false);
    expect(stockRes.errors.some((e) => e.includes('outside safe stock bounds'))).toBe(true);
  });
});

// ---------------------------------------------------------------------------
// 2. DuckBread IAP WebHID Flasher Tests
// ---------------------------------------------------------------------------

describe('DuckBread IAP Flasher (373B:210D)', () => {
  it('sends exact 64B packets (no leading 0x00), enforces 1200ms settle + 20ms*pages erase, 54B AA 03 chunks, OR ACK, and releases guards', async () => {
    const bin = packIapContainer(makeSyntheticCustomPayload({ length: PAGE_SIZE * 2 })); // 2 pages = 4096 B
    const transport = new MockIapTransport();
    const sleeps: number[] = [];
    const progressEvents: IapFlashProgress[] = [];
    const guards = makeMockGuards();

    const result = await flashFirmwareIap(transport, bin, {
      sleep: async (ms) => {
        sleeps.push(ms);
      },
      onProgress: (p) => progressEvents.push(p),
      acquireWakeLock: guards.acquireWakeLock,
      enableBeforeUnloadLock: guards.enableBeforeUnloadLock,
      checkBattery: guards.checkBattery,
      rebootWaitMs: 0,
    });

    const expectedChunks = countIapChunks(PAGE_SIZE * 2); // 2 * ceil(2048/54) = 76
    expect(result.ok).toBe(true);
    expect(result.pagesFlashed).toBe(2);
    expect(result.chunksWritten).toBe(expectedChunks);

    // Exact timings: 1200ms settle, then 20ms * 2 pages = 40ms erase wait
    expect(sleeps).toEqual([IAP_SETTLE_MS, 2 * IAP_ERASE_MS_PER_PAGE]);

    // Guards acquired and released
    expect(guards.state).toEqual({
      wakeAcquired: true,
      wakeReleased: true,
      beforeUnloadEnabled: true,
      beforeUnloadReleased: true,
    });

    // Total sent packets: AA 01 + AA 02 + 76 * AA 03 + AA 96 = 79
    expect(transport.sentReports.length).toBe(expectedChunks + 3);

    // Every single packet MUST be reportId = 0, exact 64 bytes, starting with 0xAA (NO leading 0x00!)
    for (const r of transport.sentReports) {
      expect(r.reportId).toBe(0);
      expect(r.data.length).toBe(64);
      expect(r.data[0]).toBe(0xaa);
      expect(r.data[63]).toBe(computeIapOrCheck(r.data));
    }

    // Check AA 01 Init & AA 02 Erase packets
    const initPkt = transport.sentReports[0].data;
    expect(initPkt[1]).toBe(0x01);
    expect(Array.from(initPkt.slice(2, 6))).toEqual([0, 0, 0, 2]); // 2 pages BE
    expect(Array.from(initPkt.slice(6, 10))).toEqual([0x08, 0x01, 0x00, 0x00]); // 0x08010000 BE

    const erasePkt = transport.sentReports[1].data;
    expect(erasePkt[1]).toBe(0x02);
    expect(Array.from(erasePkt.slice(2, 6))).toEqual([0, 0, 0, 2]);
    expect(Array.from(erasePkt.slice(6, 10))).toEqual([0x08, 0x01, 0x00, 0x00]);

    // Check first AA 03 write chunk (54 bytes at 0x08010000)
    const firstChunk = transport.sentReports[2].data;
    expect(firstChunk[1]).toBe(0x03);
    expect(Array.from(firstChunk.slice(2, 6))).toEqual([0x08, 0x01, 0x00, 0x00]);
    expect(firstChunk[6]).toBe(0); // chunkIdx 0
    expect(firstChunk[7]).toBe(CHUNK_SIZE); // 54 bytes
    expect(firstChunk[8]).toBe(0); // not last chunk in page

    // Check last chunk of page 0 (chunk index 37, length 2048 % 54 = 50, isLast = 1)
    const lastPage0Chunk = transport.sentReports[2 + 37].data;
    expect(lastPage0Chunk[6]).toBe(37);
    expect(lastPage0Chunk[7]).toBe(2048 % CHUNK_SIZE);
    expect(lastPage0Chunk[8]).toBe(1);

    // Check final AA 96 Reboot packet
    const rebootPkt = transport.sentReports[transport.sentReports.length - 1].data;
    expect(rebootPkt[1]).toBe(0x96);
    expect(rebootPkt[63]).toBe(0xaa | 0x96);

    // Progress milestones reached 100%
    expect(progressEvents[progressEvents.length - 1].stage).toBe('done');
    expect(progressEvents[progressEvents.length - 1].percent).toBe(100);
  });

  it('aborts immediately on AA 03 reply[63] OR-checksum ACK mismatch and still releases guards', async () => {
    const bin = packIapContainer(makeSyntheticCustomPayload({ length: PAGE_SIZE }));
    const transport = new MockIapTransport({ corruptAckAtChunk: 3 });
    const guards = makeMockGuards();

    await expect(
      flashFirmwareIap(transport, bin, {
        sleep: async () => {},
        acquireWakeLock: guards.acquireWakeLock,
        enableBeforeUnloadLock: guards.enableBeforeUnloadLock,
        checkBattery: guards.checkBattery,
      }),
    ).rejects.toThrow(/Write ACK mismatch/);

    // Stopped at Init + Erase + 3 chunks = 5 packets (never continued to AA 96)
    expect(transport.sentReports.length).toBe(5);
    expect(guards.state.wakeReleased).toBe(true);
    expect(guards.state.beforeUnloadReleased).toBe(true);
  });

  it('treats USB disconnect / NetworkError / InvalidStateError / timeout immediately on AA 96 as Success', async () => {
    const bin = packIapContainer(makeSyntheticCustomPayload({ length: PAGE_SIZE }));
    const disconnectErrors = [
      Object.assign(new Error('Failed to write the report'), { name: 'NetworkError' }),
      Object.assign(new Error('The device was disconnected'), { name: 'InvalidStateError' }),
      new Error('AA 96 Reboot: timed out waiting for reply'),
    ];

    for (const err of disconnectErrors) {
      const transport = new MockIapTransport({ rebootError: err });
      const guards = makeMockGuards();
      const res = await flashFirmwareIap(transport, bin, {
        sleep: async () => {},
        acquireWakeLock: guards.acquireWakeLock,
        enableBeforeUnloadLock: guards.enableBeforeUnloadLock,
        checkBattery: guards.checkBattery,
      });

      expect(res.ok).toBe(true);
      expect(res.rebootDisconnected).toBe(true);
      expect(guards.state.wakeReleased).toBe(true);
      expect(guards.state.beforeUnloadReleased).toBe(true);
    }
  });

  it('refuses invalid firmware or low battery BEFORE sending any USB packet', async () => {
    const badBin = packIapContainer(makeSyntheticCustomPayload({ corruptCrc: true }));
    const transport = new MockIapTransport();
    const guards = makeMockGuards();

    await expect(
      flashFirmwareIap(transport, badBin, {
        sleep: async () => {},
        acquireWakeLock: guards.acquireWakeLock,
        enableBeforeUnloadLock: guards.enableBeforeUnloadLock,
        checkBattery: guards.checkBattery,
      }),
    ).rejects.toThrow(/Firmware verification failed/);
    expect(transport.sentReports.length).toBe(0);

    const goodBin = packIapContainer(makeSyntheticCustomPayload());
    const lowBatGuards = makeMockGuards({
      ok: false,
      status: 'battery_low',
      level: 0.15,
      charging: false,
      message: 'Battery is at 15% (<= 20%) without AC power.',
    });

    await expect(
      flashFirmwareIap(transport, goodBin, {
        sleep: async () => {},
        acquireWakeLock: lowBatGuards.acquireWakeLock,
        enableBeforeUnloadLock: lowBatGuards.enableBeforeUnloadLock,
        checkBattery: lowBatGuards.checkBattery,
      }),
    ).rejects.toThrow(/15%/);
    expect(transport.sentReports.length).toBe(0);
  });
});
