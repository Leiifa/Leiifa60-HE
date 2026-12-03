/**
 * Client-side DuckBread IAP firmware verifier for MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7).
 *
 * 100% parity with `d:\Madlions\src\iap.rs`:
 * - Hard-locked load base `0x08010000` (32 KB factory DuckBread IAP bootloader
 *   at `0x08000000..0x08007FFF` is NEVER touched).
 * - Strict board identity gate: requires normal `373B:1122` and boot `373B:210D`;
 *   explicitly blocks MAD60 HE V1 (`373B:1053..105D`).
 * - Strict payload bounds: `<= 120 KB` (`122880` B, strictly below `WL_BASE_ADDRESS = 0x0802E000`)
 *   for custom `libhmk` builds, `<= 176 KB` (`180224` B) for stock HE 1.01 images.
 * - Exact `IapFileInfo` 18-byte container framing: 14-byte big-endian header + payload +
 *   4-byte big-endian trailing checksum `(0x55555555 - sum(payload)) >>> 0`.
 * - Cortex-M4 vector table sanity (8-byte aligned MSP in 96 KB SRAM, odd Thumb vectors in app flash).
 * - Custom `libhmk` checks: Page-0 `MD60` metadata + IEEE 802.3 CRC32 self-check and
 *   non-looping Page-0 NMI/HardFault/MemManage/BusFault/UsageFault handlers (rejects `0xE7FE` `b .`).
 */

export const IAP_NORMAL_VID = 0x373b;
export const IAP_NORMAL_PID = 0x1122;
export const IAP_BOOT_VID = 0x373b;
export const IAP_BOOT_PID = 0x210d;
export const IAP_BLOCKED_V1_PID_MIN = 0x1053;
export const IAP_BLOCKED_V1_PID_MAX = 0x105d;

export const APP_BASE = 0x08010000;
export const BOOTLOADER_BASE = 0x08000000;
export const BOOTLOADER_END = 0x08007fff;
export const WL_BASE_ADDRESS = 0x0802e000;

export const APP_MIN_LEN = 0x200; // 512 B
export const APP_MAX_LEN_STOCK = 176 * 1024; // 180224 B
export const APP_MAX_LEN_CUSTOM = 120 * 1024; // 122880 B (strictly below WL_BASE_ADDRESS)

export const PAGE_SIZE = 0x800; // 2 KB AT32F405xC flash page
export const CHUNK_SIZE = 0x36; // 54 B per AA 03 packet
export const CHECKSUM_SEED = 0x55555555;

export const SRAM_MIN_MSP = 0x20000400;
export const SRAM_END_96K = 0x20018000;
export const SRAM_CUSTOM_TOP = 0x20017ff0;

export const THUMB_INFINITE_LOOP = 0xe7fe; // `b .`
export const IAP_HEADER_LEN = 14;
export const IAP_TRAILER_LEN = 4;
export const IAP_CONTAINER_OVERHEAD = IAP_HEADER_LEN + IAP_TRAILER_LEN; // 18 bytes

export type FirmwareKind = 'custom' | 'stock';

export interface VerifyFirmwareOptions {
  /** Force expected firmware kind. When omitted, auto-detects via Page-0 `MD60` header. */
  expectedKind?: FirmwareKind;
  /** Optional pinned full SHA-256 hex digest (case-insensitive). */
  expectedSha256?: string;
  /** Optional pinned SHA-256 hex prefix (case-insensitive, e.g. `'6e7a8ddb'`). */
  expectedSha256Prefix?: string;
  /**
   * Optional target load address check. MUST be `0x08010000` if supplied;
   * any other address (such as `0x08000000`) is hard-rejected.
   */
  loadAddress?: number;
}

export interface IapImageInfo {
  size: number;
  payloadSize: number;
  pageCount: number;
  loadAddress: number;
  checksum: number;
  expectedChecksum: number;
  crc32: number;
  page0Crc32: number | null;
  sha256: string;
  normalVidPid: string;
  bootVidPid: string;
  msp: number;
  resetVector: number;
  hardFaultVector: number;
  verMajor: number;
  verMinor: number;
  versionTag: string;
  payload: Uint8Array;
}

export interface IapVerifyResult {
  ok: boolean;
  kind: FirmwareKind;
  errors: string[];
  warnings: string[];
  info: IapImageInfo;
}

/** Standard IEEE 802.3 CRC32 (matches `crc32_ieee` in `src/iap.rs` and `zlib.crc32`). */
export function crc32Ieee(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i];
    for (let bit = 0; bit < 8; bit++) {
      const mask = -(crc & 1);
      crc = (crc >>> 1) ^ (0xedb88320 & mask);
    }
  }
  return (~crc) >>> 0;
}

/** Compute uppercase 64-character SHA-256 hex digest via Web Crypto API (Chromium & Node 24). */
export async function computeSha256Hex(bytes: Uint8Array): Promise<string> {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const digest = await globalThis.crypto.subtle.digest('SHA-256', copy.buffer);
  const view = new Uint8Array(digest);
  let hex = '';
  for (let i = 0; i < view.length; i++) {
    hex += view[i].toString(16).padStart(2, '0');
  }
  return hex.toUpperCase();
}

/** Compute the DuckBread IAP container checksum: `(0x55555555 - sum(payload)) >>> 0`. */
export function computeIapChecksum(payload: Uint8Array): number {
  let sum = 0;
  for (let i = 0; i < payload.length; i++) {
    sum = (sum + payload[i]) >>> 0;
  }
  return (CHECKSUM_SEED - sum) >>> 0;
}

function hex16(v: number): string {
  return (v & 0xffff).toString(16).toUpperCase().padStart(4, '0');
}

function hex32(v: number): string {
  return (v >>> 0).toString(16).toUpperCase().padStart(8, '0');
}

function formatVidPid(vid: number, pid: number): string {
  return `${hex16(vid)}:${hex16(pid)}`;
}

function isBlockedV1VidPid(vid: number, pid: number): boolean {
  return vid === IAP_NORMAL_VID && pid >= IAP_BLOCKED_V1_PID_MIN && pid <= IAP_BLOCKED_V1_PID_MAX;
}

function readU16BE(buf: Uint8Array, off: number): number {
  return ((buf[off] << 8) | buf[off + 1]) >>> 0;
}

function readU32BE(buf: Uint8Array, off: number): number {
  return (((buf[off] << 24) | (buf[off + 1] << 16) | (buf[off + 2] << 8) | buf[off + 3]) >>> 0);
}

function readU16LE(buf: Uint8Array, off: number): number {
  return (buf[off] | (buf[off + 1] << 8)) >>> 0;
}

function readU32LE(buf: Uint8Array, off: number): number {
  return ((buf[off] | (buf[off + 1] << 8) | (buf[off + 2] << 16) | (buf[off + 3] << 24)) >>> 0);
}

/** Locate ASCII `"MD60"` signature within Page 0 of the payload, or return -1. */
function findMd60Offset(payload: Uint8Array): number {
  const limit = Math.min(PAGE_SIZE, payload.length);
  for (let i = 0; i + 4 <= limit; i++) {
    if (
      payload[i] === 0x4d && // 'M'
      payload[i + 1] === 0x44 && // 'D'
      payload[i + 2] === 0x36 && // '6'
      payload[i + 3] === 0x30 // '0'
    ) {
      return i;
    }
  }
  return -1;
}

/**
 * Verify a DuckBread `IapFileInfo` `.bin` firmware image completely offline.
 * Never throws on bad images; all failures are returned in `result.errors`.
 */
export async function verifyFirmwareImage(
  input: Uint8Array | ArrayBuffer,
  options?: VerifyFirmwareOptions,
): Promise<IapVerifyResult> {
  const raw = input instanceof Uint8Array ? input : new Uint8Array(input);
  const sha256 = await computeSha256Hex(raw);
  const errors: string[] = [];
  const warnings: string[] = [];

  const targetLoadAddr = options?.loadAddress ?? APP_BASE;
  if (targetLoadAddr !== APP_BASE) {
    errors.push(
      `Forbidden load base 0x${hex32(targetLoadAddr)}: load address is hard-locked to 0x${hex32(APP_BASE)} (32 KB factory bootloader 0x08000000..0x08007FFF must never be touched)`,
    );
  }

  if (options?.expectedSha256) {
    const want = options.expectedSha256.trim().toUpperCase();
    if (sha256 !== want) {
      errors.push(`SHA-256 mismatch: got ${sha256}, expected ${want}`);
    }
  }

  if (options?.expectedSha256Prefix) {
    const prefix = options.expectedSha256Prefix.trim().toUpperCase();
    if (!sha256.startsWith(prefix)) {
      errors.push(`SHA-256 prefix mismatch: got ${sha256.slice(0, prefix.length)}, expected prefix ${prefix}`);
    }
  }

  const defaultKind: FirmwareKind = options?.expectedKind ?? 'custom';

  if (raw.length < IAP_CONTAINER_OVERHEAD) {
    errors.push(`File too small (${raw.length} bytes < ${IAP_CONTAINER_OVERHEAD}-byte IapFileInfo minimum)`);
    return {
      ok: false,
      kind: defaultKind,
      errors,
      warnings,
      info: {
        size: raw.length,
        payloadSize: 0,
        pageCount: 0,
        loadAddress: targetLoadAddr,
        checksum: 0,
        expectedChecksum: 0,
        crc32: 0,
        page0Crc32: null,
        sha256,
        normalVidPid: '0000:0000',
        bootVidPid: '0000:0000',
        msp: 0,
        resetVector: 0,
        hardFaultVector: 0,
        verMajor: 0,
        verMinor: 0,
        versionTag: '0.00',
        payload: new Uint8Array(0),
      },
    };
  }

  // Parse 14-byte big-endian IapFileInfo header (matching src/iap.rs lines 316-322)
  const nVid = readU16BE(raw, 0);
  const nPid = readU16BE(raw, 2);
  const bVid = readU16BE(raw, 4);
  const bPid = readU16BE(raw, 6);
  const verMajor = raw[8];
  const verMinor = raw[9];
  const fwLen = readU32BE(raw, 10);

  const normalVidPid = formatVidPid(nVid, nPid);
  const bootVidPid = formatVidPid(bVid, bPid);
  const versionTag = `${verMajor.toString(16).toUpperCase()}.${verMinor.toString(16).toUpperCase().padStart(2, '0')}`;

  // Strict board identity gate
  if (isBlockedV1VidPid(nVid, nPid)) {
    errors.push(
      `Blocked MAD60 HE V1 firmware detected (normal VID:PID ${normalVidPid}). V1 (373B:1053..105D) is incompatible with MAD60 HE V2 (373B:1122).`,
    );
  } else if (nVid !== IAP_NORMAL_VID || nPid !== IAP_NORMAL_PID) {
    errors.push(`Wrong normal VID:PID ${normalVidPid} (expected 373B:1122)`);
  }

  if (isBlockedV1VidPid(bVid, bPid)) {
    errors.push(
      `Blocked MAD60 HE V1 bootloader VID:PID detected (${bootVidPid}). Expected MAD60 HE V2 DuckBread IAP (373B:210D).`,
    );
  } else if (bVid !== IAP_BOOT_VID || bPid !== IAP_BOOT_PID) {
    errors.push(`Wrong boot VID:PID ${bootVidPid} (expected 373B:210D)`);
  }

  // Validate exact container length
  const expectedLen = fwLen + IAP_CONTAINER_OVERHEAD;
  const lengthValid = Number.isSafeInteger(expectedLen) && raw.length === expectedLen;
  if (!lengthValid) {
    errors.push(`Length mismatch: file is ${raw.length} B, header expects ${expectedLen} B (payload ${fwLen} B + 18 B framing)`);
    return {
      ok: false,
      kind: defaultKind,
      errors,
      warnings,
      info: {
        size: raw.length,
        payloadSize: fwLen,
        pageCount: Math.ceil(fwLen / PAGE_SIZE),
        loadAddress: targetLoadAddr,
        checksum: 0,
        expectedChecksum: 0,
        crc32: 0,
        page0Crc32: null,
        sha256,
        normalVidPid,
        bootVidPid,
        msp: 0,
        resetVector: 0,
        hardFaultVector: 0,
        verMajor,
        verMinor,
        versionTag,
        payload: new Uint8Array(0),
      },
    };
  }

  const payload = raw.slice(IAP_HEADER_LEN, IAP_HEADER_LEN + fwLen);
  const pageCount = Math.ceil(fwLen / PAGE_SIZE);

  // Detect or enforce firmware kind
  const md60Offset = findMd60Offset(payload);
  const hasMd60 = md60Offset !== -1;
  const kind: FirmwareKind = options?.expectedKind ?? (hasMd60 ? 'custom' : 'stock');
  const isCustom = kind === 'custom';

  if (options?.expectedKind === 'stock' && hasMd60) {
    errors.push('Expected stock firmware image, but payload contains custom libhmk Page-0 MD60 signature');
  }

  // Strict payload bounds check
  const maxLen = isCustom ? APP_MAX_LEN_CUSTOM : APP_MAX_LEN_STOCK;
  if (fwLen < APP_MIN_LEN || fwLen > maxLen) {
    errors.push(
      `Payload size ${fwLen} B outside safe ${kind} bounds [${APP_MIN_LEN}..${maxLen}] B${
        isCustom ? ' (must remain strictly below WL_BASE_ADDRESS 0x0802E000)' : ''
      }`,
    );
  }

  // Exact trailing checksum verification: (0x55555555 - sum(payload)) >>> 0
  const storedChecksum = readU32BE(raw, raw.length - IAP_TRAILER_LEN);
  const expectedChecksum = computeIapChecksum(payload);
  if (storedChecksum !== expectedChecksum) {
    errors.push(
      `Checksum mismatch: stored 0x${hex32(storedChecksum)} !== expected 0x${hex32(expectedChecksum)}`,
    );
  }

  // Cortex-M4 vector table sanity (offsets 0..28)
  let msp = 0;
  let resetVector = 0;
  let hardFaultVector = 0;

  if (payload.length < 28) {
    errors.push(`Payload too small for Cortex-M4 vector table (${payload.length} B < 28 B)`);
  } else {
    msp = readU32LE(payload, 0);
    resetVector = readU32LE(payload, 4);
    const nmi = readU32LE(payload, 8);
    hardFaultVector = readU32LE(payload, 12);
    const memManage = readU32LE(payload, 16);
    const busFault = readU32LE(payload, 20);
    const usageFault = readU32LE(payload, 24);

    const appEnd = (APP_BASE + fwLen) >>> 0;
    const maxMsp = isCustom ? SRAM_CUSTOM_TOP : SRAM_END_96K;

    if (msp < SRAM_MIN_MSP || msp > maxMsp || (msp & 7) !== 0) {
      errors.push(
        `Invalid initial MSP 0x${hex32(msp)} (must be 8-byte aligned inside [0x${hex32(SRAM_MIN_MSP)}..0x${hex32(maxMsp)}])`,
      );
    }

    const vectors: ReadonlyArray<readonly [string, number, boolean]> = [
      ['Reset_Handler', resetVector, false],
      ['NMI_Handler', nmi, true],
      ['HardFault_Handler', hardFaultVector, true],
      ['MemManage_Handler', memManage, true],
      ['BusFault_Handler', busFault, true],
      ['UsageFault_Handler', usageFault, true],
    ];

    for (const [name, vec, checkLoop] of vectors) {
      const addr = (vec & ~1) >>> 0;
      const isThumb = (vec & 1) === 1;
      const inAppRange = addr >= APP_BASE && addr < appEnd;

      if (!isThumb || !inAppRange) {
        const bootOverlap =
          addr >= BOOTLOADER_BASE && addr < APP_BASE
            ? ' (wrong load base: overlaps factory bootloader region 0x08000000..0x0800FFFF)'
            : '';
        const thumbHint = !isThumb ? ' (non-Thumb even address)' : '';
        errors.push(
          `Invalid ${name} vector 0x${hex32(vec)} for app base 0x${hex32(APP_BASE)}${thumbHint}${bootOverlap}`,
        );
        continue;
      }

      if (isCustom) {
        if (addr >= APP_BASE + PAGE_SIZE) {
          errors.push(`${name} at 0x${hex32(addr)} is outside Page 0 (0x08010000..0x080107FF)`);
        } else if (checkLoop) {
          const off = (addr - APP_BASE) >>> 0;
          if (off + 1 >= payload.length) {
            errors.push(`${name} at 0x${hex32(addr)} extends past payload end`);
          } else {
            const opcode = readU16LE(payload, off);
            if (opcode === THUMB_INFINITE_LOOP) {
              errors.push(`${name} starts with infinite loop 'b .' (0xE7FE) at 0x${hex32(addr)}`);
            }
          }
        }
      }
    }
  }

  // Page-0 MD60 self-CRC32 check for custom builds
  let page0Crc32: number | null = null;
  let crc32 = crc32Ieee(payload);

  if (isCustom) {
    const p0End = Math.min(PAGE_SIZE, payload.length);
    if (md60Offset === -1) {
      errors.push('Missing Page-0 MD60 self-CRC32 header');
    } else if (md60Offset + 16 > p0End) {
      errors.push('MD60 header crosses Page 0 boundary');
    } else {
      const hdrLen = readU32LE(payload, md60Offset + 4);
      const hdrCrc = readU32LE(payload, md60Offset + 8);
      if (hdrLen !== payload.length) {
        errors.push(`MD60 header app_len=${hdrLen} !== payload length ${payload.length}`);
      }
      const tmp = payload.slice();
      tmp.fill(0, md60Offset + 4, md60Offset + 12);
      const calc = crc32Ieee(tmp);
      if (calc !== hdrCrc) {
        errors.push(`MD60 Page-0 self-CRC32 mismatch: header 0x${hex32(hdrCrc)} !== calc 0x${hex32(calc)}`);
      }
      page0Crc32 = hdrCrc;
      crc32 = hdrCrc;
    }
  } else if (versionTag !== '1.01') {
    warnings.push(`Stock image version tag is ${versionTag} (tested reference is HE 1.01)`);
  }

  return {
    ok: errors.length === 0,
    kind,
    errors,
    warnings,
    info: {
      size: raw.length,
      payloadSize: fwLen,
      pageCount,
      loadAddress: targetLoadAddr,
      checksum: storedChecksum,
      expectedChecksum,
      crc32,
      page0Crc32,
      sha256,
      normalVidPid,
      bootVidPid,
      msp,
      resetVector,
      hardFaultVector,
      verMajor,
      verMinor,
      versionTag,
      payload: errors.length === 0 ? payload : new Uint8Array(0),
    },
  };
}
