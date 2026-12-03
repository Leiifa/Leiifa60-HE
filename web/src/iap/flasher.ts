/**
 * WebHID DuckBread IAP firmware flasher (`373B:210D`, `0x00FF/0x0001`, 64-byte packets).
 *
 * Exact empirical parity with `d:\Madlions\src\iap.rs`:
 * - Pre-flight: runs `verifyFirmwareImage()` FIRST, checks battery guard, acquires
 *   Screen Wake Lock (with `visibilitychange` re-acquire) and `beforeunload` lock,
 *   and always releases guards in `finally`.
 * - Hard-locked load address `0x08010000` (32 KB factory bootloader untouched).
 * - Exact 64-byte packets sent via `sendReport(0, pkt)` with NO leading `0x00` byte.
 * - `1200 ms` settle wait after opening `373B:210D`.
 * - `AA 01` Init + `AA 02` Erase, followed by `20 ms * pageCount` erase wait.
 * - Streams payload in `54`-byte `AA 03` chunks, verifying per-packet bitwise-OR ACK
 *   `reply[1] === 0x03 && reply[63] === sent[63]`.
 * - Final `AA 96` Finish & Reboot: explicitly treats USB disconnect / `NetworkError` /
 *   `InvalidStateError` / timeout immediately after sending `AA 96` as **Success**.
 */

import { BOOT_PID, BOOT_VID, IAP_PACKET_SIZE } from '../hid/constants';
import {
  acquireWakeLock,
  checkBatteryForFlash,
  enableBeforeUnloadLock,
  type BatteryCheckResult,
  type WakeLockGuard,
} from '../hid/guards';
import {
  HidCommandQueue,
  isExpectedDisconnectError,
  type HidTransport,
} from '../hid/queue';
import {
  APP_BASE,
  CHUNK_SIZE,
  PAGE_SIZE,
  verifyFirmwareImage,
  type IapVerifyResult,
  type VerifyFirmwareOptions,
} from './verifier';

export const IAP_SETTLE_MS = 1200;
export const IAP_ERASE_MS_PER_PAGE = 20;
export const IAP_INIT_TIMEOUT_MS = 3000;
export const IAP_ERASE_TIMEOUT_MS = 5000;
export const IAP_WRITE_TIMEOUT_MS = 3000;
export const IAP_REBOOT_WAIT_MS = 1500;

export type IapFlashStage =
  | 'verify'
  | 'preflight'
  | 'settle'
  | 'init'
  | 'erase'
  | 'write'
  | 'reboot'
  | 'done';

export interface IapFlashProgress {
  stage: IapFlashStage;
  currentChunk: number;
  totalChunks: number;
  percent: number;
  message: string;
}

export interface IapFlashOptions {
  verifyOptions?: VerifyFirmwareOptions;
  onProgress?: (progress: IapFlashProgress) => void;
  /** Injectable sleep function for deterministic, fast unit tests. */
  sleep?: (ms: number) => Promise<void>;
  /** Injectable battery guard override (defaults to `checkBatteryForFlash`). */
  checkBattery?: () => Promise<BatteryCheckResult>;
  /** Injectable Wake Lock override (defaults to `acquireWakeLock`). */
  acquireWakeLock?: () => Promise<WakeLockGuard>;
  /** Injectable `beforeunload` lock override (defaults to `enableBeforeUnloadLock`). */
  enableBeforeUnloadLock?: () => () => void;
  /** Optional override for post-`AA 96` optional reply wait (defaults to `1500` ms). */
  rebootWaitMs?: number;
}

export interface IapFlashResult {
  ok: true;
  verifyResult: IapVerifyResult;
  pagesFlashed: number;
  chunksWritten: number;
  /** True when the keyboard disconnected/timed out immediately on `AA 96` reboot (normal & expected). */
  rebootDisconnected: boolean;
  batteryStatus: BatteryCheckResult;
}

/** Bitwise-OR of bytes `0..62` stored at `pkt[63]` (matches `or_check` in `src/iap.rs`). */
export function computeIapOrCheck(pkt: Uint8Array): number {
  let acc = 0;
  for (let i = 0; i < 63; i++) {
    acc |= pkt[i];
  }
  return acc & 0xff;
}

function defaultSleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function writeU32BE(buf: Uint8Array, off: number, val: number): void {
  buf[off] = (val >>> 24) & 0xff;
  buf[off + 1] = (val >>> 16) & 0xff;
  buf[off + 2] = (val >>> 8) & 0xff;
  buf[off + 3] = val & 0xff;
}

function hex8(v: number): string {
  return (v & 0xff).toString(16).toUpperCase().padStart(2, '0');
}

function hex32(v: number): string {
  return (v >>> 0).toString(16).toUpperCase().padStart(8, '0');
}

function isTimeoutError(err: unknown): boolean {
  if (!err || typeof err !== 'object') return false;
  const msg = 'message' in err && typeof err.message === 'string' ? err.message.toLowerCase() : '';
  return msg.includes('timed out') || msg.includes('timeout');
}

/** Build a 64-byte `AA 01` (Init) or `AA 02` (Erase) header command packet. */
export function buildIapHeaderPacket(cmd: 0x01 | 0x02, pageCount: number): Uint8Array {
  const pkt = new Uint8Array(IAP_PACKET_SIZE);
  pkt[0] = 0xaa;
  pkt[1] = cmd;
  writeU32BE(pkt, 2, pageCount >>> 0);
  writeU32BE(pkt, 6, APP_BASE >>> 0);
  pkt[63] = computeIapOrCheck(pkt);
  return pkt;
}

/** Build a 64-byte `AA 03` chunk write packet (up to 54 bytes of payload). */
export function buildIapWritePacket(
  absAddr: number,
  chunkIdx: number,
  chunk: Uint8Array,
  isLastChunkInPage: boolean,
): Uint8Array {
  if ((absAddr >>> 0) < APP_BASE) {
    throw new Error(
      `Refusing to write below hard-locked APP_BASE 0x${hex32(APP_BASE)} (got 0x${hex32(absAddr)})`,
    );
  }
  if (chunk.length === 0 || chunk.length > CHUNK_SIZE) {
    throw new Error(`Invalid IAP chunk length ${chunk.length} (expected 1..${CHUNK_SIZE})`);
  }
  const pkt = new Uint8Array(IAP_PACKET_SIZE);
  pkt[0] = 0xaa;
  pkt[1] = 0x03;
  writeU32BE(pkt, 2, absAddr >>> 0);
  pkt[6] = chunkIdx & 0xff;
  pkt[7] = chunk.length & 0xff;
  pkt[8] = isLastChunkInPage ? 1 : 0;
  pkt.set(chunk, 9);
  pkt[63] = computeIapOrCheck(pkt);
  return pkt;
}

/** Build the 64-byte `AA 96` Finish & Reboot packet. */
export function buildIapRebootPacket(): Uint8Array {
  const pkt = new Uint8Array(IAP_PACKET_SIZE);
  pkt[0] = 0xaa;
  pkt[1] = 0x96;
  pkt[63] = computeIapOrCheck(pkt);
  return pkt;
}

/** Count total 54-byte `AA 03` chunks across all 2 KB flash pages for `payloadLength`. */
export function countIapChunks(payloadLength: number): number {
  const pageCount = Math.ceil(payloadLength / PAGE_SIZE);
  let total = 0;
  for (let p = 0; p < pageCount; p++) {
    const start = p * PAGE_SIZE;
    const len = Math.min(PAGE_SIZE, payloadLength - start);
    total += Math.ceil(len / CHUNK_SIZE);
  }
  return total;
}

/**
 * Flash a firmware `.bin` image onto DuckBread IAP bootloader (`373B:210D`).
 * Always verifies the image offline BEFORE touching USB or erasing flash.
 */
export async function flashFirmwareIap(
  target: HidTransport | HidCommandQueue,
  firmwareBytes: Uint8Array | ArrayBuffer,
  options: IapFlashOptions = {},
): Promise<IapFlashResult> {
  const sleep = options.sleep ?? defaultSleep;
  const batteryCheckFn = options.checkBattery ?? checkBatteryForFlash;
  const wakeLockFn = options.acquireWakeLock ?? acquireWakeLock;
  const beforeUnloadFn = options.enableBeforeUnloadLock ?? enableBeforeUnloadLock;
  const rebootWaitMs = options.rebootWaitMs ?? IAP_REBOOT_WAIT_MS;
  const emit = (p: IapFlashProgress) => {
    options.onProgress?.(p);
  };

  const queue = target instanceof HidCommandQueue ? target : new HidCommandQueue(target);
  const transport = queue.transport;

  // 1. Mandatory offline verification FIRST
  emit({
    stage: 'verify',
    currentChunk: 0,
    totalChunks: 0,
    percent: 0,
    message: 'Verifying firmware image offline (header, checksum, vectors, CRC32, SHA-256)…',
  });

  const verifyResult = await verifyFirmwareImage(firmwareBytes, options.verifyOptions);
  if (!verifyResult.ok) {
    throw new Error(`Firmware verification failed: ${verifyResult.errors.join('; ')}`);
  }

  // 2. Verify connected transport identity is DuckBread IAP (373B:210D, 64B)
  if (transport.vendorId !== BOOT_VID || transport.productId !== BOOT_PID) {
    const got = `${transport.vendorId.toString(16).toUpperCase().padStart(4, '0')}:${transport.productId
      .toString(16)
      .toUpperCase()
      .padStart(4, '0')}`;
    throw new Error(
      `Wrong USB device for IAP flashing: got ${got}, expected DuckBread IAP bootloader 373B:210D`,
    );
  }
  if (transport.packetSize !== IAP_PACKET_SIZE) {
    throw new Error(
      `Invalid IAP transport packetSize ${transport.packetSize} (expected ${IAP_PACKET_SIZE} bytes)`,
    );
  }

  // 3. Battery safety guard
  emit({
    stage: 'preflight',
    currentChunk: 0,
    totalChunks: 0,
    percent: 2,
    message: 'Checking power safety and acquiring Wake Lock…',
  });

  const batteryStatus = await batteryCheckFn();
  if (!batteryStatus.ok) {
    throw new Error(batteryStatus.message);
  }

  const payload = verifyResult.info.payload;
  const pageCount = verifyResult.info.pageCount;
  const totalChunks = countIapChunks(payload.length);

  // 4. Acquire browser guards (Wake Lock + beforeunload), always released in finally
  let wakeLock: WakeLockGuard | null = null;
  let releaseBeforeUnload: (() => void) | null = null;

  try {
    wakeLock = await wakeLockFn();
    releaseBeforeUnload = beforeUnloadFn();

    return await queue.withExclusiveLock(async () => {
      if (!transport.opened) {
        await transport.open();
      }

      // 5. Empirical 1200 ms settle wait after opening 373B:210D
      emit({
        stage: 'settle',
        currentChunk: 0,
        totalChunks,
        percent: 4,
        message: `Opened 373B:210D bootloader · settling (${IAP_SETTLE_MS} ms) before flashing ${payload.length} B (${pageCount} pages) to 0x${hex32(APP_BASE)}…`,
      });
      await sleep(IAP_SETTLE_MS);

      // 6. AA 01 Init
      emit({
        stage: 'init',
        currentChunk: 0,
        totalChunks,
        percent: 7,
        message: `Sending AA 01 Init (${pageCount} pages @ 0x${hex32(APP_BASE)})…`,
      });
      const initPkt = buildIapHeaderPacket(0x01, pageCount);
      const initReply = await queue.transact(initPkt, {
        match: (r) => r.length >= 2 && r[0] === 0xaa,
        timeoutMs: IAP_INIT_TIMEOUT_MS,
        label: 'AA 01 Init',
      });
      if (initReply[0] !== 0xaa || initReply[1] !== 0x01) {
        throw new Error(`AA 01 Init unexpected reply ${hex8(initReply[0])} ${hex8(initReply[1])}`);
      }

      // 7. AA 02 Erase + wait 20 ms * pageCount
      emit({
        stage: 'erase',
        currentChunk: 0,
        totalChunks,
        percent: 10,
        message: `Erasing ${pageCount} application pages (32 KB bootloader untouched)…`,
      });
      const erasePkt = buildIapHeaderPacket(0x02, pageCount);
      const eraseReply = await queue.transact(erasePkt, {
        match: (r) => r.length >= 2 && r[0] === 0xaa,
        timeoutMs: IAP_ERASE_TIMEOUT_MS,
        label: 'AA 02 Erase',
      });
      if (eraseReply[0] !== 0xaa || eraseReply[1] !== 0x02) {
        throw new Error(`AA 02 Erase unexpected reply ${hex8(eraseReply[0])} ${hex8(eraseReply[1])}`);
      }
      await sleep(pageCount * IAP_ERASE_MS_PER_PAGE);

      // 8. AA 03 Write pages in 54-byte chunks with strict bitwise-OR ACK check
      let chunksWritten = 0;
      for (let pageIdx = 0; pageIdx < pageCount; pageIdx++) {
        const pageStart = pageIdx * PAGE_SIZE;
        const pageSlice = payload.subarray(pageStart, Math.min(pageStart + PAGE_SIZE, payload.length));
        const chunksInPage = Math.ceil(pageSlice.length / CHUNK_SIZE);

        for (let chunkIdx = 0; chunkIdx < chunksInPage; chunkIdx++) {
          const offInPage = chunkIdx * CHUNK_SIZE;
          const chunk = pageSlice.subarray(offInPage, Math.min(offInPage + CHUNK_SIZE, pageSlice.length));
          const absAddr = (APP_BASE + pageStart + offInPage) >>> 0;
          const pkt = buildIapWritePacket(absAddr, chunkIdx, chunk, chunkIdx + 1 === chunksInPage);

          const reply = await queue.transact(pkt, {
            match: (r) => r.length >= 2 && r[0] === 0xaa,
            timeoutMs: IAP_WRITE_TIMEOUT_MS,
            label: `AA 03 write page ${pageIdx} chunk ${chunkIdx} (0x${hex32(absAddr)})`,
          });

          if (reply.length < IAP_PACKET_SIZE || reply[1] !== 0x03 || reply[63] !== pkt[63]) {
            throw new Error(
              `Write ACK mismatch at 0x${hex32(absAddr)}: sent cmd 0x03 or=0x${hex8(pkt[63])}, recv cmd 0x${hex8(
                reply[1] ?? 0,
              )} or=0x${hex8(reply[63] ?? 0)}`,
            );
          }

          chunksWritten++;
          const percent = 12 + Math.round((chunksWritten / totalChunks) * 83);
          emit({
            stage: 'write',
            currentChunk: chunksWritten,
            totalChunks,
            percent,
            message: `Writing page ${pageIdx + 1}/${pageCount} (chunk ${chunksWritten}/${totalChunks})…`,
          });
        }
      }

      // 9. AA 96 Finish & Reboot (USB disconnect / NetworkError / InvalidStateError / timeout = SUCCESS!)
      emit({
        stage: 'reboot',
        currentChunk: totalChunks,
        totalChunks,
        percent: 97,
        message: 'Sending AA 96 Finish & Reboot into new firmware…',
      });

      const rebootPkt = buildIapRebootPacket();
      let rebootDisconnected = false;
      try {
        await queue.sendNoReply(rebootPkt, {
          ignoreDisconnectError: false,
          label: 'AA 96 Reboot',
        });
        // Give the bootloader a brief moment to disconnect/reboot cleanly without hanging tests.
        if (rebootWaitMs > 0) {
          await sleep(rebootWaitMs);
        }
      } catch (err) {
        if (isExpectedDisconnectError(err) || isTimeoutError(err)) {
          rebootDisconnected = true;
        } else {
          throw err;
        }
      }

      emit({
        stage: 'done',
        currentChunk: totalChunks,
        totalChunks,
        percent: 100,
        message: 'Flash complete! Keyboard is rebooting into the new firmware.',
      });

      return {
        ok: true,
        verifyResult,
        pagesFlashed: pageCount,
        chunksWritten,
        rebootDisconnected,
        batteryStatus,
      };
    });
  } finally {
    if (releaseBeforeUnload) {
      releaseBeforeUnload();
    }
    if (wakeLock) {
      await wakeLock.release();
    }
  }
}
