import { describe, it, expect, vi, afterEach } from 'vitest';
import {
  ACT2_LIMITS,
  ALL_MAD60_HID_FILTERS,
  BLOCKED_V1_PIDS,
  BOOT_PID,
  BlockedV1DeviceError,
  CMD_ANALOG_INFO_HD,
  CMD_GET_ACTUATION_HD,
  CMD_GET_HEALTH,
  CMD_GET_PERF_CONFIG,
  CMD_SET_ACTUATION_HD,
  CMD_SET_PERF_CONFIG,
  DEMO_PROFILES,
  DemoController,
  HEALTH_EXT_WIRE_LEN,
  HEALTH_FEAT_FLAGS,
  HID_ENDPOINTS,
  HYPER_TACHYON_PRESETS,
  HidCommandQueue,
  IAP_PACKET_SIZE,
  IAP_USAGE,
  IAP_USAGE_PAGE,
  LIBHMK_CMD,
  LIBHMK_LIMITS,
  LIBHMK_PACKET_SIZE,
  LIBHMK_PID,
  LIBHMK_USAGE,
  LIBHMK_USAGE_PAGE,
  LINUX_UDEV_RULE,
  LibhmkClient,
  OFFICIAL_STOCK_CDN_URL,
  PERF_CONFIG_WIRE_LEN,
  PERF_FLAGS,
  PERF_MAX_PRIORITY_KEYS,
  PERF_MAX_PRIORITY_MUXES,
  RGB_IND_FLAGS,
  STOCK_PACKET_SIZE,
  STOCK_PID,
  STOCK_USAGE,
  STOCK_USAGE_PAGE,
  VID,
  WebHidTransport,
  acquireWakeLock,
  actuationHdFromLegacy,
  actuationHdToLegacy,
  canAddPriorityKey,
  checkBatteryForFlash,
  classifyHidDevice,
  cloneLibhmkStatus,
  computeDraftDiff,
  countPriorityMuxes,
  createDefaultLocalPrefs,
  decodeActuation,
  decodeActuationHdChunk,
  decodeAdvancedKey,
  decodeAnalogChunk,
  decodeAnalogHdChunk,
  decodeFirmwareVersion,
  decodeGamepadOptions,
  decodeHealthReply,
  decodeKeyCalChunk,
  decodeMacroNode,
  decodeOptionsReply,
  decodePerfConfigReply,
  decodeRgbGlobalState,
  decodeRgbIndicators,
  decodeRgbLayer,
  decodeSwitchTypesReply,
  detectCustomReleaseVersion,
  displayMmFor,
  encodePerfConfigPayload,
  encodeSetActuationHdRange,
  encodeSetPerfConfigRequest,
  fiveUmToMm,
  isActuationHdPackedValid,
  mmToFiveUm,
  packActuationHd,
  trimPriorityKeysToMaxMuxes,
  unpackActuationHd,
  encodeSwitchTypesRequest,
  estimateHyperTachyonRates,
  formatLibhmkVersion,
  frameHidPayload,
  getFiltersForMode,
  isBlockedV1Pid,
  keysToPriorityMaskBigInt,
  mmToDistFor,
  normalizeLocalPrefs,
  priorityMaskBigIntToKeys,
  requestKeyboardDevice,
  sanitizePriorityKeys,
  sanitizeSwitchType,
  type HidTransport,
  type InputReportListener,
} from '../index';

interface SentFrame {
  reportId: number;
  data: Uint8Array;
}

class MockHidTransport implements HidTransport {
  readonly packetSize: number;
  readonly vendorId: number;
  readonly productId: number;
  readonly productName: string;
  opened = false;
  readonly sent: SentFrame[] = [];
  readonly listeners = new Set<InputReportListener>();
  onSend?: (reportId: number, data: Uint8Array, transport: MockHidTransport) => void | Promise<void>;

  constructor(packetSize: number, productId = LIBHMK_PID) {
    this.packetSize = packetSize;
    this.vendorId = VID;
    this.productId = productId;
    this.productName = 'Mock MAD60 HE V2';
  }

  async open(): Promise<void> {
    this.opened = true;
  }

  async close(): Promise<void> {
    this.opened = false;
  }

  async sendReport(reportId: number, data: Uint8Array): Promise<void> {
    this.sent.push({ reportId, data: new Uint8Array(data) });
    if (this.onSend) {
      await this.onSend(reportId, new Uint8Array(data), this);
    }
  }

  addInputReportListener(listener: InputReportListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  emitInput(data: Uint8Array | number[], reportId = 0): void {
    const bytes = data instanceof Uint8Array ? data : new Uint8Array(data);
    for (const listener of [...this.listeners]) {
      listener(reportId, bytes);
    }
  }
}

function pad(bytes: number[], size: number): Uint8Array {
  const out = new Uint8Array(size);
  out.set(bytes);
  return out;
}

describe('HID constants & MAD60 HE V1 PID blocking', () => {
  it('defines exact VID, PIDs, UsagePages, Usages, packet sizes, URL, and udev rule', () => {
    expect(VID).toBe(0x373b);
    expect(HID_ENDPOINTS.stock).toMatchObject({
      vendorId: 0x373b,
      productId: 0x1122,
      usagePage: 0xff60,
      usage: 0x0061,
      packetSize: 32,
    });
    expect(HID_ENDPOINTS.bootloader).toMatchObject({
      vendorId: 0x373b,
      productId: 0x210d,
      usagePage: 0x00ff,
      usage: 0x0001,
      packetSize: 64,
    });
    expect(HID_ENDPOINTS.custom).toMatchObject({
      vendorId: 0x373b,
      productId: 0x1123,
      usagePage: 0xffab,
      usage: 0x00ab,
      packetSize: 64,
    });
    expect(OFFICIAL_STOCK_CDN_URL).toContain('cdn.atk.pro');
    expect(LINUX_UDEV_RULE).toBe(
      'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="373b", MODE="0666", TAG+="uaccess"',
    );
  });

  it('blocks every MAD60 HE V1 PID in 0x1053..0x105D and allows V2 PIDs', () => {
    expect(BLOCKED_V1_PIDS.length).toBe(11);
    for (let pid = 0x1053; pid <= 0x105d; pid++) {
      expect(isBlockedV1Pid(pid)).toBe(true);
      expect(classifyHidDevice({ vendorId: VID, productId: pid })).toBe('blocked_v1');
    }
    expect(isBlockedV1Pid(0x1052)).toBe(false);
    expect(isBlockedV1Pid(0x105e)).toBe(false);
    expect(isBlockedV1Pid(STOCK_PID)).toBe(false);
    expect(isBlockedV1Pid(LIBHMK_PID)).toBe(false);
    expect(isBlockedV1Pid(BOOT_PID)).toBe(false);

    expect(classifyHidDevice({ vendorId: VID, productId: STOCK_PID })).toBe('stock');
    expect(classifyHidDevice({ vendorId: VID, productId: LIBHMK_PID })).toBe('custom');
    expect(classifyHidDevice({ vendorId: VID, productId: BOOT_PID })).toBe('bootloader');
    expect(classifyHidDevice({ vendorId: 0x1234, productId: LIBHMK_PID })).toBe('disconnected');
  });

  it('always specifies BOTH VID:PID and usagePage/usage in WebHID filters and excludes V1', () => {
    expect(ALL_MAD60_HID_FILTERS).toHaveLength(3);
    for (const f of ALL_MAD60_HID_FILTERS) {
      expect(f.vendorId).toBe(VID);
      expect(typeof f.productId).toBe('number');
      expect(typeof f.usagePage).toBe('number');
      expect(typeof f.usage).toBe('number');
      expect(isBlockedV1Pid(f.productId!)).toBe(false);
    }

    expect(getFiltersForMode('stock')).toEqual([
      { vendorId: VID, productId: STOCK_PID, usagePage: STOCK_USAGE_PAGE, usage: STOCK_USAGE },
    ]);
    expect(getFiltersForMode('bootloader')).toEqual([
      { vendorId: VID, productId: BOOT_PID, usagePage: IAP_USAGE_PAGE, usage: IAP_USAGE },
    ]);
    expect(getFiltersForMode('custom')).toEqual([
      { vendorId: VID, productId: LIBHMK_PID, usagePage: LIBHMK_USAGE_PAGE, usage: LIBHMK_USAGE },
    ]);
  });

  it('hard-rejects a blocked V1 device if returned by requestDevice', async () => {
    const origNav = globalThis.navigator;
    Object.defineProperty(globalThis, 'navigator', {
      configurable: true,
      value: {
        hid: {
          requestDevice: vi.fn().mockResolvedValue([
            { vendorId: VID, productId: 0x1058, productName: 'MAD60 HE V1', collections: [] },
          ]),
          getDevices: vi.fn().mockResolvedValue([]),
        },
      },
    });
    try {
      await expect(requestKeyboardDevice()).rejects.toBeInstanceOf(BlockedV1DeviceError);
    } finally {
      Object.defineProperty(globalThis, 'navigator', { configurable: true, value: origNav });
    }
  });
});

describe('WebHID 32B/64B framing (NO leading 0x00 report-ID byte)', () => {
  it('frames Stock 32B and IAP/Custom 64B commands with command at byte 0', () => {
    const stockFrame = frameHidPayload([0x02, 0x96, 0x00], STOCK_PACKET_SIZE);
    expect(stockFrame.byteLength).toBe(32);
    expect(stockFrame[0]).toBe(0x02);
    expect(stockFrame[1]).toBe(0x96);
    expect(stockFrame[2]).toBe(0x00);
    expect(stockFrame[31]).toBe(0x00);

    const iapFrame = frameHidPayload([0xaa, 0x01, 0x00, 0x00, 0x00, 0x17], IAP_PACKET_SIZE);
    expect(iapFrame.byteLength).toBe(64);
    expect(iapFrame[0]).toBe(0xaa);
    expect(iapFrame[1]).toBe(0x01);
    expect(iapFrame[5]).toBe(0x17);

    const customFrame = frameHidPayload([LIBHMK_CMD.FIRMWARE_VERSION], LIBHMK_PACKET_SIZE);
    expect(customFrame.byteLength).toBe(64);
    expect(customFrame[0]).toBe(0x00);

    expect(() => frameHidPayload([], 64)).toThrow();
    expect(() => frameHidPayload(new Uint8Array(33), 32)).toThrow();
    expect(() => frameHidPayload(new Uint8Array(65), 64)).toThrow();
  });

  it('WebHidTransport sends reportId=0 with exact payload length and rejects 33B/65B frames', async () => {
    const sendReport = vi.fn().mockResolvedValue(undefined);
    const mockDevice = {
      vendorId: VID,
      productId: STOCK_PID,
      productName: 'MAD60 HE V2',
      opened: true,
      open: vi.fn(),
      close: vi.fn(),
      sendReport,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    } as unknown as HIDDevice;

    const transport = new WebHidTransport(mockDevice, 32);
    const payload = frameHidPayload([0x96, 0x96, 0x96, 0x98], 32);
    await transport.sendReport(0, payload);

    expect(sendReport).toHaveBeenCalledTimes(1);
    const [reportId, data] = sendReport.mock.calls[0] as [number, Uint8Array];
    expect(reportId).toBe(0);
    expect(data.byteLength).toBe(32);
    expect(Array.from(data.slice(0, 4))).toEqual([0x96, 0x96, 0x96, 0x98]);

    await expect(transport.sendReport(0, new Uint8Array(33))).rejects.toThrow(/exact 32 bytes/);
  });
});

describe('HidCommandQueue single-flight serialization, opcode matching, and polling pause', () => {
  it('strictly serializes concurrent commands (max 1 in flight) and ignores wrong opcodes', async () => {
    const transport = new MockHidTransport(64);
    const queue = new HidCommandQueue(transport);
    let maxInFlight = 0;
    let currentInFlight = 0;

    transport.onSend = (_rid, data, t) => {
      currentInFlight += 1;
      maxInFlight = Math.max(maxInFlight, currentInFlight);
      expect(queue.activeInFlight).toBe(1);
      expect(_rid).toBe(0);
      expect(data.byteLength).toBe(64);
      const cmd = data[0];
      setTimeout(() => {
        // Emit an unsolicited packet with wrong opcode first — queue MUST ignore it
        t.emitInput(pad([0xfe, 0x11, 0x22], 64));
        // Then emit the real matching opcode reply
        t.emitInput(pad([cmd, 0xaa, 0xbb], 64));
        currentInFlight -= 1;
      }, 10);
    };

    const [r1, r2, r3] = await Promise.all([
      queue.transact([0x00]),
      queue.transact([0x08]),
      queue.transact([0x09]),
    ]);

    expect(maxInFlight).toBe(1);
    expect(r1[0]).toBe(0x00);
    expect(r2[0]).toBe(0x08);
    expect(r3[0]).toBe(0x09);
    expect(transport.listeners.size).toBe(0);
  });

  it('cleans up inputreport listeners on timeout', async () => {
    const transport = new MockHidTransport(64);
    const queue = new HidCommandQueue(transport);

    await expect(queue.transact([0x08], { timeoutMs: 25 })).rejects.toThrow(/timed out/);
    expect(transport.listeners.size).toBe(0);
    expect(queue.activeInFlight).toBe(0);
  });

  it('sendNoReply handles expected USB disconnect errors when ignoreDisconnectError is true', async () => {
    const transport = new MockHidTransport(32, STOCK_PID);
    const queue = new HidCommandQueue(transport);

    transport.onSend = () => {
      const err = new Error('The device was disconnected.');
      err.name = 'NetworkError';
      throw err;
    };

    await expect(
      queue.sendNoReply([0x96, 0x96, 0x96, 0x98], { ignoreDisconnectError: true }),
    ).resolves.toBeUndefined();
    expect(transport.sent[0].reportId).toBe(0);
    expect(transport.sent[0].data.byteLength).toBe(32);
    expect(Array.from(transport.sent[0].data.slice(0, 4))).toEqual([0x96, 0x96, 0x96, 0x98]);
  });

  it('withExclusiveLock pauses 60 Hz depth polling and allows nested queue transactions without deadlock', async () => {
    const transport = new MockHidTransport(64);
    const queue = new HidCommandQueue(transport);
    const client = new LibhmkClient(queue);
    let pollCallsDuringLock = 0;
    let insideLock = false;

    transport.onSend = (_rid, data, t) => {
      const cmd = data[0];
      if (insideLock && cmd === LIBHMK_CMD.ANALOG_INFO) {
        pollCallsDuringLock += 1;
      }
      queueMicrotask(() => {
        if (cmd === LIBHMK_CMD.ANALOG_INFO) {
          t.emitInput(pad([LIBHMK_CMD.ANALOG_INFO], 64));
        } else if (cmd === LIBHMK_CMD.GET_PROFILE) {
          t.emitInput(pad([LIBHMK_CMD.GET_PROFILE, 2], 64));
        }
      });
    };

    const samplesReceived: number[] = [];
    client.startDepthPolling(
      (samples) => {
        samplesReceived.push(samples.length);
      },
      { intervalMs: 10 },
    );

    await new Promise((r) => setTimeout(r, 35));
    expect(samplesReceived.length).toBeGreaterThan(0);

    const profile = await queue.withExclusiveLock(async () => {
      expect(queue.pollingPaused).toBe(true);
      insideLock = true;
      await new Promise((r) => setTimeout(r, 45));
      const p = await client.getProfile();
      insideLock = false;
      return p;
    });

    client.stopDepthPolling();
    expect(profile).toBe(2);
    expect(queue.pollingPaused).toBe(false);
    expect(pollCallsDuringLock).toBe(0);
  });
});

describe('Custom libhmk golden-byte binary decoders (exact parity with src/libhmk.rs)', () => {
  it('decodes firmware version (LE u16) and formats decimal vMajor.Minor', () => {
    const rep = pad([LIBHMK_CMD.FIRMWARE_VERSION, 0x09, 0x02], 64);
    const ver = decodeFirmwareVersion(rep);
    expect(ver).toBe(0x0209);
    expect(formatLibhmkVersion(ver)).toBe('v2.09');
    expect(formatLibhmkVersion(0x0108)).toBe('v1.08');
  });

  it('decodes LibhmkOptions preserving unknown reserved bits (libhmk.rs line 2026)', () => {
    // 0b0000_1010_0000_0111 = 0x0A07 -> LE bytes [0x07, 0x0A]
    const rep = pad([LIBHMK_CMD.GET_OPTIONS, 0x07, 0x0a], 64);
    const opts = decodeOptionsReply(rep);
    expect(opts.xinputEnabled).toBe(true);
    expect(opts.highPollingRateEnabled).toBe(true);
    expect(opts.rawExtra).toBe(0x0a02);
  });

  it('decodes Actuation and matches mm/dist monotonicity & 0.05 mm round-trips', () => {
    const act = decodeActuation(new Uint8Array([38, 10, 15, 1]));
    expect(act).toEqual({ actuationPoint: 38, rtDown: 10, rtUp: 15, continuous: true });

    expect(mmToDistFor(0.5, 3.4)).toBe(38);
    expect(displayMmFor(38, 3.4).toFixed(2)).toBe('0.50');
    expect(mmToDistFor(1.5, 4.0)).toBe(96);
    expect(displayMmFor(96, 4.0).toFixed(2)).toBe('1.50');

    for (const travel of [3.4, 3.5, 4.0]) {
      let prev = -1;
      for (let d = 0; d <= 255; d++) {
        const v = displayMmFor(d, travel);
        expect(v).toBeGreaterThan(prev);
        prev = v;
      }
    }
  });

  it('decodes all 6 AdvancedKey wire variants from golden bytes', () => {
    // NullBind (Rappy Snappy): layer=0, key=29, type=1, secondary=31, behavior=4, bottom=220
    expect(decodeAdvancedKey(new Uint8Array([0, 29, 1, 31, 4, 220, 0, 0, 0, 0, 0, 0]))).toEqual({
      layer: 0,
      key: 29,
      data: { kind: 'null_bind', secondaryKey: 31, behavior: 4, bottomOutPoint: 220 },
    });

    // DKS: layer=0, key=16, type=2, keycodes=[0x18,0x7C,0,0], bitmap=[0x81,0x24,0,0], bottom=210
    expect(
      decodeAdvancedKey(new Uint8Array([0, 16, 2, 0x18, 0x7c, 0, 0, 0x81, 0x24, 0, 0, 210])),
    ).toEqual({
      layer: 0,
      key: 16,
      data: {
        kind: 'dks',
        keycodes: [0x18, 0x7c, 0, 0],
        bitmap: [0x81, 0x24, 0, 0],
        bottomOutPoint: 210,
      },
    });

    // TapHold: layer=1, key=28, type=3, tap=0x27, hold=0x7B, tapping_term=185 (0x00B9 LE), hold_on_other=1
    expect(
      decodeAdvancedKey(new Uint8Array([1, 28, 3, 0x27, 0x7b, 0xb9, 0x00, 1, 0, 0, 0, 0])),
    ).toEqual({
      layer: 1,
      key: 28,
      data: {
        kind: 'tap_hold',
        tapKeycode: 0x27,
        holdKeycode: 0x7b,
        tappingTerm: 185,
        holdOnOtherKeyPress: true,
      },
    });

    // Toggle: layer=0, key=41, type=4, keycode=0x7C, tapping_term=200 (0x00C8 LE)
    expect(decodeAdvancedKey(new Uint8Array([0, 41, 4, 0x7c, 0xc8, 0x00, 0, 0, 0, 0, 0, 0]))).toEqual({
      layer: 0,
      key: 41,
      data: { kind: 'toggle', keycode: 0x7c, tappingTerm: 200 },
    });

    // Macro: layer=0, key=5, type=5, head=3
    expect(decodeAdvancedKey(new Uint8Array([0, 5, 5, 3, 0, 0, 0, 0, 0, 0, 0, 0]))).toEqual({
      layer: 0,
      key: 5,
      data: { kind: 'macro', head: 3 },
    });

    // None
    expect(decodeAdvancedKey(new Uint8Array(12))).toEqual({
      layer: 0,
      key: 0,
      data: { kind: 'none' },
    });
  });

  it('decodes MacroNode packed 16-bit LE action/delay and GamepadOptions flags', () => {
    // action=2, delay=450 -> packed = 2 | (450 << 3) = 3602 = 0x0E12 -> LE [0x12, 0x0E]
    expect(decodeMacroNode(new Uint8Array([0x02, 0x12, 0x0e, 7]))).toEqual({
      keycode: 0x02,
      action: 2,
      delay: 450,
      next: 7,
    });
    // action=3, delay=8191 (0x1FFF) -> packed = 3 | (0x1FFF << 3) = 0xFFFB -> LE [0xFB, 0xFF], next=0xFF
    expect(decodeMacroNode(new Uint8Array([0x26, 0xfb, 0xff, 0xff]))).toEqual({
      keycode: 0x26,
      action: 3,
      delay: 8191,
      next: 0xff,
    });

    const gp = decodeGamepadOptions(new Uint8Array([15, 0, 80, 70, 180, 195, 240, 255, 0b1110]));
    expect(gp).toEqual({
      analogCurve: [
        [15, 0],
        [80, 70],
        [180, 195],
        [240, 255],
      ],
      keyboardEnabled: false,
      gamepadOverride: true,
      squareJoystick: true,
      snappyJoystick: true,
    });
  });

  it('decodes RGB state, layer, and v2.09 RgbIndicators (including byte 1 reserved padding)', () => {
    const st = decodeRgbGlobalState(
      new Uint8Array([170, 1, 1, 6, 2, 3, 1, 2, 3, 250, 200, 100]),
    );
    expect(st).toEqual({
      brightness: 170,
      brightnessUnlock: true,
      tachyonMode: true,
      presetId: 6,
      baseMode: 2,
      baseDir: 3,
      baseColorA: { r: 1, g: 2, b: 3 },
      baseColorB: { r: 250, g: 200, b: 100 },
    });

    const layer = decodeRgbLayer(
      new Uint8Array([6, 1, 4, 120, 48, 255, 0, 255, 204, 255, 208, 0]),
    );
    expect(layer).toEqual({
      fxType: 6,
      blend: 1,
      dir: 4,
      speed: 120,
      width: 48,
      opacity: 255,
      colorA: { r: 0, g: 255, b: 204 },
      colorB: { r: 255, g: 208, b: 0 },
    });

    // RgbIndicators: 26 bytes -> [0]=flags, [1]=0x00 reserved, [2..4]=caps, [5..13]=fn1..3, [14..25]=groups
    const indBuf = new Uint8Array(26);
    indBuf[0] = RGB_IND_FLAGS.DEFAULT_FLAGS & ~RGB_IND_FLAGS.SHOW_IN_TACHYON;
    indBuf[1] = 0x00;
    indBuf.set([0xff, 0xff, 0xff], 2); // caps
    indBuf.set([0x00, 0xd4, 0xff], 5); // fn1
    indBuf.set([0xc0, 0x84, 0xfc], 8); // fn2
    indBuf.set([0x34, 0xd3, 0x99], 11); // fn3
    indBuf.set([0xff, 0xc4, 0x00], 14); // nav
    indBuf.set([0x38, 0xbd, 0xf8], 17); // fkey
    indBuf.set([0x34, 0xd3, 0x99], 20); // media
    indBuf.set([0xc0, 0x84, 0xfc], 23); // sys

    const ind = decodeRgbIndicators(indBuf);
    expect(ind.capsEnabled).toBe(true);
    expect(ind.fnEnabled).toBe(true);
    expect(ind.showInTachyon).toBe(false);
    expect(ind.capsColor).toEqual({ r: 0xff, g: 0xff, b: 0xff });
    expect(ind.fnLayerColors[0]).toEqual({ r: 0x00, g: 0xd4, b: 0xff });
    expect(ind.groupNavColor).toEqual({ r: 0xff, g: 0xc4, b: 0x00 });
    expect(ind.groupSysColor).toEqual({ r: 0xc0, g: 0x84, b: 0xfc });
  });

  it('decodes analog info chunks (LE u16 ADC + u8 distance) and key calibration chunks', () => {
    const analogRep = new Uint8Array(64);
    analogRep[0] = LIBHMK_CMD.ANALOG_INFO;
    // Key 42: adc = 1500 (0x05DC LE = [0xDC, 0x05]), dist = 128 (~2.00 mm)
    analogRep[1] = 0xdc;
    analogRep[2] = 0x05;
    analogRep[3] = 128;
    const chunk = decodeAnalogChunk(analogRep, 42, 4.0);
    expect(chunk).toHaveLength(19); // 61 - 42 = 19 keys in final chunk
    expect(chunk[0].keyIndex).toBe(42);
    expect(chunk[0].adc).toBe(1500);
    expect(chunk[0].distance).toBe(128);
    expect(chunk[0].mm).toBeCloseTo(2.0078, 3);

    const calRep = new Uint8Array(64);
    calRep[0] = LIBHMK_CMD.GET_KEY_CALIBRATION;
    // Key 0: live=1380 (0x0564), saved=1225 (0x04C9) -> unsaved expansion (+155 > 123)
    calRep[1] = 0x64;
    calRep[2] = 0x05;
    calRep[3] = 0xc9;
    calRep[4] = 0x04;
    // Key 1: live=1285 (0x0505), saved=1225 (0x04C9) -> normal gaming flex (+60 <= 123, healthy)
    calRep[5] = 0x05;
    calRep[6] = 0x05;
    calRep[7] = 0xc9;
    calRep[8] = 0x04;
    const cal = decodeKeyCalChunk(calRep, 2);
    expect(cal[0]).toEqual({
      liveSpan: 1380,
      savedSpan: 1225,
      isSaved: true,
      isUnsavedExpansion: true,
      needsCalibration: true,
    });
    expect(cal[1]).toEqual({
      liveSpan: 1285,
      savedSpan: 1225,
      isSaved: true,
      isUnsavedExpansion: false,
      needsCalibration: false,
    });
  });

  it('LibhmkClient.readStatus() reads full 61-key status and handles rebootToBootloader (0x02)', async () => {
    const transport = new MockHidTransport(64);
    transport.onSend = (_rid, data, t) => {
      const cmd = data[0];
      if (cmd === LIBHMK_CMD.BOOTLOADER) {
        const err = new Error('Device disconnected after bootloader jump');
        err.name = 'NetworkError';
        throw err;
      }
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        rep[0] = cmd;
        switch (cmd) {
          case LIBHMK_CMD.FIRMWARE_VERSION:
            // Real v2.09 hardware returns libhmk HID protocol 0x0108 ('v1.08')
            rep[1] = 0x08;
            rep[2] = 0x01;
            break;
          case LIBHMK_CMD.GET_PROFILE:
            rep[1] = 1; // Profile P2
            break;
          case LIBHMK_CMD.GET_OPTIONS:
            rep[1] = 0x05; // xinput + 8kHz
            rep[2] = 0x00;
            break;
          case LIBHMK_CMD.GET_KEYMAP:
            rep.fill(0x02, 1, 62);
            break;
          case LIBHMK_CMD.GET_ACTUATION_MAP:
            for (let i = 0; i < 15; i++) {
              rep[1 + i * 4] = 64;
              rep[2 + i * 4] = 10;
              rep[3 + i * 4] = 10;
              rep[4 + i * 4] = 1;
            }
            break;
          case LIBHMK_CMD.GET_ADVANCED_KEYS: {
            const off = data[2] | (data[3] << 8);
            const total = LIBHMK_LIMITS.NUM_ADVANCED_KEYS * LIBHMK_LIMITS.ADV_KEY_WIRE_LEN;
            rep[1] = Math.min(60, total - off);
            break;
          }
          case LIBHMK_CMD.GET_MACROS: {
            const off = data[2] | (data[3] << 8);
            const total = LIBHMK_LIMITS.NUM_MACRO_NODES * LIBHMK_LIMITS.MACRO_NODE_WIRE_LEN;
            rep[1] = Math.min(60, total - off);
            break;
          }
          case LIBHMK_CMD.GET_GAMEPAD_BUTTONS:
            rep[1 + 16] = 16;
            break;
          case LIBHMK_CMD.GET_GAMEPAD_OPTIONS:
            rep.set([10, 0, 90, 85, 170, 170, 245, 255, 0x0b], 1);
            break;
          case LIBHMK_CMD.RGB_GET_STATE:
            rep.set([166, 0, 1, 6, 1, 0, 0xff, 0xb8, 0x20, 0xff, 0xb8, 0x20], 1);
            break;
          case LIBHMK_CMD.RGB_GET_LAYER:
            rep.set([6, 0, 0, 128, 128, 255, 0xff, 0xc4, 0x00, 0xff, 0xff, 0xff], 1);
            break;
          case LIBHMK_CMD.RGB_GET_PER_KEY:
            break;
          case LIBHMK_CMD.RGB_GET_INDICATORS:
            rep[1] = RGB_IND_FLAGS.DEFAULT_FLAGS;
            break;
          case LIBHMK_CMD.GET_KEY_CALIBRATION:
            // Simulate older firmware returning CMD_UNKNOWN (0xFF) gracefully
            rep[0] = LIBHMK_CMD.UNKNOWN;
            break;
          case LIBHMK_CMD.GET_SWITCH_TYPES:
            // Simulate v2.09 firmware returning CMD_UNKNOWN (0xFF) gracefully
            rep[0] = LIBHMK_CMD.UNKNOWN;
            break;
          case LIBHMK_CMD.GET_HEALTH:
            // Simulate v2.09 firmware returning CMD_UNKNOWN (0xFF) gracefully
            rep[0] = LIBHMK_CMD.UNKNOWN;
            break;
          case LIBHMK_CMD.GET_PERF_CONFIG:
            // Simulate v2.09 firmware returning CMD_UNKNOWN (0xFF) gracefully
            rep[0] = LIBHMK_CMD.UNKNOWN;
            break;
        }
        t.emitInput(rep);
      });
    };

    const client = new LibhmkClient(transport);
    const status = await client.readStatus();

    expect(status.version).toBe(0x0108);
    expect(status.protocolVersion).toBe('v1.08');
    expect(status.versionString).toBe('v2.09');
    expect(status.profile).toBe(1);
    expect(status.options.highPollingRateEnabled).toBe(true);
    expect(status.options.xinputEnabled).toBe(true);
    expect(status.keymaps).toHaveLength(4);
    expect(status.keymaps[0]).toHaveLength(61);
    expect(status.actuation).toHaveLength(61);
    expect(status.actuation[0]).toEqual({
      actuationPoint: 64,
      rtDown: 10,
      rtUp: 10,
      continuous: true,
    });
    expect(status.advancedKeys).toHaveLength(32);
    expect(status.macros).toHaveLength(128);
    expect(status.rgb?.tachyonMode).toBe(true);
    expect(status.rgbLayers).toHaveLength(4);
    expect(status.rgbPerKey).toHaveLength(61);
    expect(status.indicators?.capsEnabled).toBe(true);
    expect(status.keyCal).toBeNull();
    expect(status.switchTypes).toBeNull();
    expect(status.health).toBeNull();
    expect(status.measuredScanHz).toBeNull();
    expect(status.perfConfig).toBeNull();

    // Verify rebootToBootloader sends exact [0x02, 0..0] (64B) and tolerates disconnect
    await expect(client.rebootToBootloader()).resolves.toBeUndefined();
    const lastSent = transport.sent[transport.sent.length - 1];
    expect(lastSent.reportId).toBe(0);
    expect(lastSent.data.byteLength).toBe(64);
    expect(lastSent.data[0]).toBe(LIBHMK_CMD.BOOTLOADER);
  });
});

describe('Browser guards & DemoController', () => {
  const origNav = globalThis.navigator;
  const origDoc = globalThis.document;

  afterEach(() => {
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: origNav });
    Object.defineProperty(globalThis, 'document', { configurable: true, value: origDoc });
  });

  it('checkBatteryForFlash blocks ONLY when !charging && level <= 0.20 and degrades gracefully', async () => {
    // Missing getBattery (Brave / Desktop / Node) -> ok
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {} });
    const unknownRes = await checkBatteryForFlash();
    expect(unknownRes.ok).toBe(true);
    expect(unknownRes.status).toBe('unknown');

    // Low battery on battery power (20%) -> BLOCKED
    Object.defineProperty(globalThis, 'navigator', {
      configurable: true,
      value: { getBattery: async () => ({ charging: false, level: 0.2 }) },
    });
    const lowRes = await checkBatteryForFlash();
    expect(lowRes.ok).toBe(false);
    expect(lowRes.status).toBe('battery_low');

    // Low battery but plugged into AC (15%) -> OK
    Object.defineProperty(globalThis, 'navigator', {
      configurable: true,
      value: { getBattery: async () => ({ charging: true, level: 0.15 }) },
    });
    const acRes = await checkBatteryForFlash();
    expect(acRes.ok).toBe(true);
    expect(acRes.status).toBe('ac');

    // On battery above 20% (21%) -> OK
    Object.defineProperty(globalThis, 'navigator', {
      configurable: true,
      value: { getBattery: async () => ({ charging: false, level: 0.21 }) },
    });
    const okBatRes = await checkBatteryForFlash();
    expect(okBatRes.ok).toBe(true);
    expect(okBatRes.status).toBe('battery_ok');
  });

  it('acquireWakeLock requests lock, re-acquires on visibilitychange, and releases cleanly', async () => {
    const releaseSpy = vi.fn().mockResolvedValue(undefined);
    const requestSpy = vi.fn().mockImplementation(async () => ({
      released: false,
      release: releaseSpy,
      addEventListener: vi.fn(),
    }));
    const docListeners = new Map<string, Set<() => void>>();

    Object.defineProperty(globalThis, 'navigator', {
      configurable: true,
      value: { wakeLock: { request: requestSpy } },
    });
    Object.defineProperty(globalThis, 'document', {
      configurable: true,
      value: {
        visibilityState: 'visible',
        addEventListener: (ev: string, fn: () => void) => {
          if (!docListeners.has(ev)) docListeners.set(ev, new Set());
          docListeners.get(ev)!.add(fn);
        },
        removeEventListener: (ev: string, fn: () => void) => {
          docListeners.get(ev)?.delete(fn);
        },
      },
    });

    const guard = await acquireWakeLock();
    expect(guard.active).toBe(true);
    expect(guard.acquired).toBe(true);
    expect(requestSpy).toHaveBeenCalledTimes(1);

    // Trigger visibilitychange -> re-acquires wake lock
    for (const fn of docListeners.get('visibilitychange') ?? []) fn();
    await Promise.resolve();
    expect(requestSpy).toHaveBeenCalledTimes(2);

    await guard.release();
    expect(guard.active).toBe(false);
    expect(releaseSpy).toHaveBeenCalledTimes(1);
    expect(docListeners.get('visibilitychange')?.size ?? 0).toBe(0);
  });

  it('DemoController switches modes/profiles and simulates 61-key live press depth', async () => {
    const demo = new DemoController('custom');
    expect(DEMO_PROFILES).toHaveLength(4);
    expect(demo.getState().mode).toBe('custom');
    expect(demo.getStatus().versionString).toBe('v2.15');
    expect(demo.getStatus().switchTypes).toHaveLength(61);
    expect(demo.getStatus().switchTypes?.[0]).toBe(4);
    expect(demo.getStatus().actuationHd).toHaveLength(61);
    expect(demo.getStatus().health).toMatchObject({
      vddaMv: 3308,
      tempDeciC: 358,
      sysclkMhz: 168,
      brownoutActive: false,
      fwMinor: 15,
    });
    expect(demo.getStatus().health?.ext).toMatchObject({
      scanToUsbUs: 18,
      minVddaMv: 3294,
      pvmBrownoutCount: 0,
      vddaScaleQ15: 32768,
    });
    expect(demo.getStatus().perfConfig).toEqual({
      antiTouch: false,
      hyperTachyon: true,
      tournamentSafe: false,
      priorityKeys: [16, 29, 30, 31],
    });
    expect(demo.getStatus().measuredScanHz).toBe(5245);
    // Factory default 3.5 mm actuation gives crisp exact 0.40 mm on WASD (index 16)
    expect(displayMmFor(demo.getStatus().actuation[16].actuationPoint, 3.5).toFixed(2)).toBe('0.40');
    expect(displayMmFor(demo.getStatus().actuation[0].actuationPoint, 3.5).toFixed(2)).toBe('1.60');

    demo.selectProfile(1);
    expect(demo.getStatus().profile).toBe(1);
    expect(demo.getStatus().rgb?.tachyonMode).toBe(true);

    demo.switchMode('stock');
    expect(demo.getState().mode).toBe('stock');
    const stockBackup = demo.getMockStockBackup();
    expect(stockBackup.he_version).toBe('1.01');
    expect(stockBackup.actuation).toHaveLength(70);
    expect(stockBackup.deadzone).toEqual({ top: 0.1, bottom: 0.1 });
    expect(stockBackup.lighting.light_info).toEqual({
      effect: 'solid',
      speed: 128,
      color: '#f3d660',
      brightness: 180,
    });
    expect(stockBackup.lighting.custom_colors.rows).toHaveLength(5);
    expect(stockBackup.lighting.custom_colors.rows.every((r) => r.length === 14)).toBe(true);

    demo.switchMode('bootloader');
    expect(demo.getState().mode).toBe('bootloader');

    demo.switchMode('custom');
    expect(demo.getStatus().version).toBe(0x0108);
    expect(demo.getStatus().protocolVersion).toBe('v1.08');
    expect(demo.getStatus().versionString).toBe('v2.15');
    demo.start({ attachKeyboard: false, intervalMs: 10 });
    expect(demo.setKeyPressedByCode('KeyW', true)).toBe(16);
    await new Promise((r) => setTimeout(r, 45));
    const snap = demo.getAnalogSnapshot();
    expect(snap).toHaveLength(61);
    expect(snap[16].mm).toBeGreaterThan(1.5);
    expect(snap[16].distance).toBeGreaterThan(90);

    demo.setKeyPressedByCode('KeyW', false);
    demo.dispose();
  });

  it('detectCustomReleaseVersion probes 0xEE/0xEC/0xEA/0xE9/0xE0 accurately for real 0x0108 hardware', () => {
    const sampleHealth = {
      vddaMv: 3308,
      pb0Adc: 2048,
      pa4Adc: 1990,
      tempDeciC: 358,
      sysclkMhz: 168,
      brownoutActive: false,
      frameSeq: 120000,
    };

    // Real v2.11 board (fwMinor=0): CMD 0x00 returns 0x0108, 0xEE health present -> 'v2.11' (update available)
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: { flags: 0x3f },
        switchTypes: new Array(61).fill(4),
        health: { ...sampleHealth, fwMinor: 0 },
      }),
    ).toEqual({
      releaseVersion: 'v2.11',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: false,
    });

    // Real v2.12 board (fwMinor=12): CMD 0x00 returns 0x0108, 0xEE health present -> 'v2.12' (update available)
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: { flags: 0x3f },
        switchTypes: new Array(61).fill(4),
        health: { ...sampleHealth, fwMinor: 12 },
      }),
    ).toEqual({
      releaseVersion: 'v2.12',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: false,
    });

    // Real v2.13 board (fwMinor=13): CMD 0x00 returns 0x0108, 0xEE health present -> 'v2.13' (update available)
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: { flags: 0x3f },
        switchTypes: new Array(61).fill(4),
        health: { ...sampleHealth, fwMinor: 13 },
      }),
    ).toEqual({
      releaseVersion: 'v2.13',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: false,
    });

    // Real v2.14 board (fwMinor=14): CMD 0x00 returns 0x0108, 0xEE + 0xEF present -> 'v2.14' Latest
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: { flags: 0x3f },
        switchTypes: new Array(61).fill(4),
        health: { ...sampleHealth, fwMinor: 14 },
        perfConfig: { antiTouch: false, hyperTachyon: true, priorityKeys: [16, 29, 30, 31] },
      }),
    ).toEqual({
      releaseVersion: 'v2.14',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: true,
    });

    // Hardware-reported fwMinor >= 12 ALWAYS overrides a stale localStorage hint (e.g. 'v2.12')
    expect(
      detectCustomReleaseVersion(
        {
          version: 0x0108,
          rgb: {},
          keyCal: [],
          indicators: {},
          switchTypes: new Array(61).fill(4),
          health: { ...sampleHealth, fwMinor: 14 },
        },
        'v2.13',
      ),
    ).toEqual({
      releaseVersion: 'v2.14',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: true,
    });

    // Respects explicit flashed release hint when 0xEE is present and fwMinor is 0/omitted
    expect(
      detectCustomReleaseVersion(
        {
          version: 0x0108,
          rgb: {},
          keyCal: [],
          indicators: {},
          switchTypes: new Array(61).fill(4),
          health: sampleHealth,
        },
        'v2.14',
      ),
    ).toEqual({
      releaseVersion: 'v2.14',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: true,
    });

    // Real v2.10 board: CMD 0x00 returns 0x0108, 0xEC switchTypes present, 0xEE health null -> 'v2.10' (not latest)
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: { flags: 0x3f },
        switchTypes: new Array(61).fill(4),
        health: null,
      }),
    ).toEqual({
      releaseVersion: 'v2.10',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: false,
    });

    // Real v2.09 board: CMD 0x00 returns 0x0108, 0xEA indicators present, 0xEC/0xEE null -> 'v2.09'
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: { flags: 0x3f },
        switchTypes: null,
        health: null,
      }),
    ).toEqual({
      releaseVersion: 'v2.09',
      protocolVersion: 'v1.08',
      isLatestV209: true,
      isLatest: false,
    });

    // v2.04-v2.08: indicators null, keyCal present
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: [{ liveSpan: 1200, savedSpan: 1200 }],
        indicators: null,
      }),
    ).toEqual({
      releaseVersion: 'v2.04–v2.08',
      protocolVersion: 'v1.08',
      isLatestV209: false,
      isLatest: false,
    });

    // v2.00-v2.03: rgb present only
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: { brightness: 166 },
        keyCal: null,
        indicators: null,
      }),
    ).toEqual({
      releaseVersion: 'v2.00–v2.03',
      protocolVersion: 'v1.08',
      isLatestV209: false,
      isLatest: false,
    });

    // Base libhmk without RGB extension -> raw protocolVersion
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: null,
        keyCal: null,
        indicators: null,
      }),
    ).toEqual({
      releaseVersion: 'v1.08',
      protocolVersion: 'v1.08',
      isLatestV209: false,
      isLatest: false,
    });
  });

  it('encodes, decodes, sanitizes, and round-trips v2.10 onboard switch types (0xEC / 0xED)', async () => {
    expect(LIBHMK_CMD.GET_SWITCH_TYPES).toBe(0xec);
    expect(LIBHMK_CMD.SET_SWITCH_TYPES).toBe(0xed);

    for (let id = 3; id <= 9; id++) {
      expect(sanitizeSwitchType(id)).toBe(id);
    }
    for (const bad of [-1, 0, 1, 2, 10, 11, 12, 255, Number.NaN]) {
      expect(sanitizeSwitchType(bad)).toBe(4);
    }

    const input = new Array<number>(61).fill(4);
    input[0] = 3;
    input[16] = 5;
    input[37] = 3;
    input[42] = 10; // broken Stock HE 1.01 ID -> normalized to 4
    input[43] = 11; // broken Stock HE 1.01 ID -> normalized to 4
    input[60] = 99;

    const req = encodeSwitchTypesRequest(input);
    expect(req.byteLength).toBe(62);
    expect(req[0]).toBe(0xed);
    expect(req[1]).toBe(3);
    expect(req[1 + 16]).toBe(5);
    expect(req[1 + 37]).toBe(3);
    expect(req[1 + 42]).toBe(4);
    expect(req[1 + 43]).toBe(4);
    expect(req[1 + 60]).toBe(4);

    // Round-trip via MockHidTransport + LibhmkClient
    const stored = new Array<number>(61).fill(4);
    const transport = new MockHidTransport(64);
    transport.onSend = (_rid, data, t) => {
      const cmd = data[0];
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        if (cmd === LIBHMK_CMD.GET_SWITCH_TYPES) {
          rep[0] = LIBHMK_CMD.GET_SWITCH_TYPES;
          for (let i = 0; i < 61; i++) rep[1 + i] = stored[i];
        } else if (cmd === LIBHMK_CMD.SET_SWITCH_TYPES) {
          for (let i = 0; i < 61; i++) stored[i] = sanitizeSwitchType(data[1 + i]);
          rep[0] = LIBHMK_CMD.SET_SWITCH_TYPES;
          rep[1] = 0x00;
        } else {
          rep[0] = LIBHMK_CMD.UNKNOWN;
        }
        t.emitInput(rep);
      });
    };

    const client = new LibhmkClient(transport);
    await client.setSwitchTypes(input);
    const readBack = await client.getSwitchTypes();
    expect(readBack).toHaveLength(61);
    expect(readBack?.[0]).toBe(3);
    expect(readBack?.[16]).toBe(5);
    expect(readBack?.[37]).toBe(3);
    expect(readBack?.[42]).toBe(4);
    expect(readBack?.[43]).toBe(4);
    expect(readBack?.[60]).toBe(4);

    // Direct decoder validation
    const rawRep = new Uint8Array(64);
    rawRep[0] = LIBHMK_CMD.GET_SWITCH_TYPES;
    rawRep.fill(4, 1, 62);
    rawRep[1 + 5] = 11; // normalized to 4
    expect(decodeSwitchTypesReply(rawRep)[5]).toBe(4);
    expect(() => decodeSwitchTypesReply(new Uint8Array(61))).toThrow();
    expect(() => encodeSwitchTypesRequest([4, 4, 4])).toThrow();
  });

  it('decodes v2.11 Board Health (0xEE) packets, handles negative temp/brownout/errors, and measures live scan Hz', async () => {
    expect(CMD_GET_HEALTH).toBe(0xee);
    expect(LIBHMK_CMD.GET_HEALTH).toBe(0xee);

    const buildHealthPacket = (opts: {
      vddaMv: number;
      pb0Adc: number;
      pa4Adc: number;
      tempDeciC: number;
      sysclkMhz: number;
      brownout: number;
      fwMinor?: number;
      frameSeq: number;
    }): Uint8Array => {
      const rep = new Uint8Array(64);
      const dv = new DataView(rep.buffer);
      rep[0] = CMD_GET_HEALTH;
      dv.setUint16(1, opts.vddaMv, true);
      dv.setUint16(3, opts.pb0Adc, true);
      dv.setUint16(5, opts.pa4Adc, true);
      dv.setInt16(7, opts.tempDeciC, true);
      dv.setUint16(9, opts.sysclkMhz, true);
      rep[11] = opts.brownout;
      rep[12] = opts.fwMinor ?? 0; // reserved / fwMinor
      dv.setUint32(13, opts.frameSeq >>> 0, true);
      return rep;
    };

    // Normal v2.12 telemetry packet
    const normalRep = buildHealthPacket({
      vddaMv: 3302,
      pb0Adc: 2485,
      pa4Adc: 3054,
      tempDeciC: 384, // 38.4 °C
      sysclkMhz: 168,
      brownout: 0,
      fwMinor: 12,
      frameSeq: 0x12345678,
    });
    expect(decodeHealthReply(normalRep)).toEqual({
      vddaMv: 3302,
      pb0Adc: 2485,
      pa4Adc: 3054,
      tempDeciC: 384,
      sysclkMhz: 168,
      brownoutActive: false,
      fwMinor: 12,
      frameSeq: 0x12345678,
    });

    // Negative temperature (-5.5 °C) + brownout active + high u32 frameSeq
    const coldBrownoutRep = buildHealthPacket({
      vddaMv: 2890,
      pb0Adc: 1900,
      pa4Adc: 1850,
      tempDeciC: -55,
      sysclkMhz: 168,
      brownout: 1,
      frameSeq: 0xfffffffe,
    });
    expect(decodeHealthReply(coldBrownoutRep)).toEqual({
      vddaMv: 2890,
      pb0Adc: 1900,
      pa4Adc: 1850,
      tempDeciC: -55,
      sysclkMhz: 168,
      brownoutActive: true,
      fwMinor: 0,
      frameSeq: 0xfffffffe,
    });

    // Short packet (< 17 bytes) & wrong opcode throw cleanly
    expect(() => decodeHealthReply(new Uint8Array(16).fill(CMD_GET_HEALTH))).toThrow(
      /Short CMD_GET_HEALTH/,
    );
    const wrongOp = new Uint8Array(64);
    wrongOp[0] = 0xec;
    expect(() => decodeHealthReply(wrongOp)).toThrow(/Unexpected CMD_GET_HEALTH opcode/);

    // Client getHealth() returns null cleanly on CMD_UNKNOWN (0xFF) for <= v2.10 firmware
    const oldTransport = new MockHidTransport(64);
    oldTransport.onSend = (_rid, _data, t) => {
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        rep[0] = LIBHMK_CMD.UNKNOWN;
        t.emitInput(rep);
      });
    };
    const oldClient = new LibhmkClient(oldTransport);
    expect(await oldClient.getHealth()).toBeNull();
    expect(await oldClient.measureHealth(50)).toBeNull();

    // Client measureHealth() computes scanHz including u32 wraparound
    let calls = 0;
    const v211Transport = new MockHidTransport(64);
    v211Transport.onSend = (_rid, data, t) => {
      expect(data[0]).toBe(CMD_GET_HEALTH);
      calls += 1;
      queueMicrotask(() => {
        const seq = calls === 1 ? 0xffffff80 : 0x00000080; // delta = 256 frames across u32 wrap
        t.emitInput(
          buildHealthPacket({
            vddaMv: 3308,
            pb0Adc: 2048,
            pa4Adc: 1990,
            tempDeciC: 358,
            sysclkMhz: 168,
            brownout: 0,
            frameSeq: seq,
          }),
        );
      });
    };
    const v211Client = new LibhmkClient(v211Transport);
    const measured = await v211Client.measureHealth(60);
    expect(measured).not.toBeNull();
    expect(measured!.health.sysclkMhz).toBe(168);
    expect(measured!.health.frameSeq).toBe(0x80);
    expect(measured!.scanHz).not.toBeNull();
    expect(measured!.scanHz!).toBeGreaterThan(1000);
    expect(measured!.scanHz!).toBeLessThan(10000);

    // Board health & measuredScanHz are read-only telemetry — never dirty the Draft diff
    const demo = new DemoController('custom');
    const base = demo.getStatus();
    const modified = cloneLibhmkStatus(base);
    modified.health = {
      vddaMv: 3120,
      pb0Adc: 2000,
      pa4Adc: 1950,
      tempDeciC: 495,
      sysclkMhz: 168,
      brownoutActive: true,
      frameSeq: 999999,
    };
    modified.measuredScanHz = 2980.5;
    const diff = computeDraftDiff(base, modified);
    expect(diff.isDirty).toBe(false);
    expect(diff.changeCount).toBe(0);
    expect(diff.ops).toHaveLength(0);

    const demoMeasured = await demo.measureHealth(50);
    expect(demoMeasured.health.sysclkMhz).toBe(168);
    expect(demoMeasured.scanHz).toBeGreaterThan(2900);
    demo.dispose();
  });

  it('encodes, decodes, and round-trips v2.14 perf config (0xEF / 0xF0) with exact 16-byte layout and u64 mask', async () => {
    expect(CMD_GET_PERF_CONFIG).toBe(0xef);
    expect(CMD_SET_PERF_CONFIG).toBe(0xf0);
    expect(LIBHMK_CMD.GET_PERF_CONFIG).toBe(0xef);
    expect(LIBHMK_CMD.SET_PERF_CONFIG).toBe(0xf0);
    expect(PERF_FLAGS.ANTI_TOUCH).toBe(0x01);
    expect(PERF_FLAGS.HYPER_TACHYON).toBe(0x02);
    expect(PERF_MAX_PRIORITY_KEYS).toBe(8);
    expect(PERF_CONFIG_WIRE_LEN).toBe(16);

    // Presets map to exact physical MAD60 keys
    expect(HYPER_TACHYON_PRESETS.map((p) => p.label)).toEqual([
      'WASD',
      "osu! L + '",
      'osu! Z + X',
      '4K D F J K',
    ]);
    // Exact Loop 1/2 mux-aware scan rates (normal = 5.25 kHz, 1-key Z = 27.1 kHz, A+D = 26.5 kHz, L+' = 19.2 kHz, WASD = 14.7 kHz)
    expect(estimateHyperTachyonRates([]).priorityKhz).toBeCloseTo(5.25, 2);
    expect(estimateHyperTachyonRates([42]).priorityKhz).toBeCloseTo(27.1, 1);
    expect(estimateHyperTachyonRates([29, 31]).priorityKhz).toBeCloseTo(26.5, 1);
    expect(estimateHyperTachyonRates([37, 39]).priorityKhz).toBeCloseTo(19.2, 1);
    expect(estimateHyperTachyonRates([16, 29, 30, 31]).priorityKhz).toBeCloseTo(14.7, 1);

    // Sanitization deduplicates, sorts, bounds-checks 0..60, caps at 8 keys & <= 4 distinct muxes
    expect(sanitizePriorityKeys([61, -1, 42, 16, 42, 60, 0, 1, 2, 3, 4, 5, 6], false)).toEqual([
      0, 1, 2, 3, 4, 5, 6, 16,
    ]);
    expect(countPriorityMuxes(sanitizePriorityKeys([16, 29, 30, 31, 56, 60]))).toBeLessThanOrEqual(
      PERF_MAX_PRIORITY_MUXES,
    );

    // Full 61-bit precision check including keys > 52 (Space=56, Fn=60) within 4 distinct muxes {0, 5, 3, 1}
    const highKeys = [29, 30, 31, 56, 60];
    expect(countPriorityMuxes(highKeys)).toBe(4);
    const mask = keysToPriorityMaskBigInt(highKeys);
    expect(priorityMaskBigIntToKeys(mask)).toEqual(highKeys);

    const cfg = {
      antiTouch: true,
      hyperTachyon: true,
      tournamentSafe: false,
      priorityKeys: highKeys,
    };
    const payload = encodePerfConfigPayload(cfg);
    expect(payload.byteLength).toBe(16);
    expect(payload[0]).toBe(0x03);
    for (let i = 1; i <= 7; i++) expect(payload[i]).toBe(0);

    const req = encodeSetPerfConfigRequest(cfg);
    expect(req.byteLength).toBe(17);
    expect(req[0]).toBe(0xf0);
    expect(Array.from(req.slice(1))).toEqual(Array.from(payload));

    const reply = new Uint8Array(64);
    reply[0] = 0xef;
    reply.set(payload, 1);
    expect(decodePerfConfigReply(reply)).toEqual(cfg);

    // Round-trip via MockHidTransport + LibhmkClient
    let stored = new Uint8Array(16);
    const transport = new MockHidTransport(64);
    transport.onSend = (_rid, data, t) => {
      const cmd = data[0];
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        if (cmd === LIBHMK_CMD.SET_PERF_CONFIG) {
          stored = data.slice(1, 17);
          rep[0] = LIBHMK_CMD.SET_PERF_CONFIG;
        } else if (cmd === LIBHMK_CMD.GET_PERF_CONFIG) {
          rep[0] = LIBHMK_CMD.GET_PERF_CONFIG;
          rep.set(stored, 1);
        } else {
          rep[0] = LIBHMK_CMD.UNKNOWN;
        }
        t.emitInput(rep);
      });
    };
    const client = new LibhmkClient(transport);
    await client.setPerfConfig(cfg);
    expect(await client.getPerfConfig()).toEqual(cfg);

    // Older firmware returning 0xFF (COMMAND_UNKNOWN) -> null cleanly
    const oldTransport = new MockHidTransport(64);
    oldTransport.onSend = (_rid, _data, t) => {
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        rep[0] = LIBHMK_CMD.UNKNOWN;
        t.emitInput(rep);
      });
    };
    const oldClient = new LibhmkClient(oldTransport);
    expect(await oldClient.getPerfConfig()).toBeNull();
  });

  it('round-trips ACT2 (0xF1 / 0xF2 / 0xF3), enforces 0.01 mm monotonicity across all 6 switch curves, and falls back on pre-v2.15', async () => {
    expect(CMD_GET_ACTUATION_HD).toBe(0xf1);
    expect(CMD_SET_ACTUATION_HD).toBe(0xf2);
    expect(CMD_ANALOG_INFO_HD).toBe(0xf3);
    expect(ACT2_LIMITS.UNIT_UM).toBe(5);
    expect(ACT2_LIMITS.MAX_UNITS).toBe(800);

    // Packed u32 LE unsigned bit-31 valid flag + 10-bit fields roundtrip
    const sample = { act5um: 70, rtDown5um: 14, rtUp5um: 22, continuous: true };
    const packed = packActuationHd(sample);
    expect(isActuationHdPackedValid(packed)).toBe(true);
    expect(packed >>> 31).toBe(1);
    expect(unpackActuationHd(packed)).toEqual(sample);

    // 0.01 mm quantization monotonicity & lossless round-trip across ALL 6 switch curves (Types 3..8)
    const switchCurves: readonly { typeId: number; travelMm: number }[] = [
      { typeId: 3, travelMm: 3.4 },
      { typeId: 4, travelMm: 3.5 },
      { typeId: 5, travelMm: 4.0 },
      { typeId: 6, travelMm: 3.5 },
      { typeId: 7, travelMm: 3.4 },
      { typeId: 8, travelMm: 3.5 },
    ];
    for (const { travelMm } of switchCurves) {
      let prevU5 = 0;
      const maxSteps = Math.round(travelMm * 100);
      for (let step = 10; step <= maxSteps; step++) {
        const mm = step / 100;
        const u5 = mmToFiveUm(mm, travelMm);
        expect(u5).toBeGreaterThan(prevU5);
        expect(fiveUmToMm(u5)).toBeCloseTo(mm, 4);
        prevU5 = u5;
      }
      // Ultra-fine 0.005 mm RT (1 unit) must never project to legacy u8 = 0 (RT disabled)
      const leg = actuationHdToLegacy(
        { act5um: 20, rtDown5um: 1, rtUp5um: 1, continuous: true },
        travelMm,
      );
      expect(leg.rtDown).toBeGreaterThanOrEqual(1);
      expect(leg.rtUp).toBeGreaterThanOrEqual(1);
      // Legacy -> ACT2 projection preserves monotonic ordering
      const back = actuationHdFromLegacy(leg, travelMm);
      expect(back.rtDown5um).toBeGreaterThanOrEqual(1);
    }

    // Wire 0xF2 encode + 0xF1 decode + 0xF3 1 um live travel over MockHidTransport
    const store = Array.from({ length: 61 }, () => ({
      act5um: 320,
      rtDown5um: 0,
      rtUp5um: 0,
      continuous: false,
    }));
    const transport = new MockHidTransport(64);
    transport.onSend = (_rid, data, t) => {
      const cmd = data[0];
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        if (cmd === LIBHMK_CMD.SET_ACTUATION_HD) {
          const offset = data[2];
          const len = data[3];
          for (let i = 0; i < len; i++) {
            const b = 4 + i * 4;
            const raw = (data[b] | (data[b + 1] << 8) | (data[b + 2] << 16) | (data[b + 3] << 24)) >>> 0;
            store[offset + i] = unpackActuationHd(raw);
          }
          rep[0] = LIBHMK_CMD.SET_ACTUATION_HD;
        } else if (cmd === LIBHMK_CMD.GET_ACTUATION_HD) {
          const offset = data[2];
          const count = Math.min(15, 61 - offset);
          rep[0] = LIBHMK_CMD.GET_ACTUATION_HD;
          for (let i = 0; i < count; i++) {
            const packedVal = packActuationHd(store[offset + i]);
            const b = 1 + i * 4;
            rep[b] = packedVal & 0xff;
            rep[b + 1] = (packedVal >>> 8) & 0xff;
            rep[b + 2] = (packedVal >>> 16) & 0xff;
            rep[b + 3] = (packedVal >>> 24) & 0xff;
          }
        } else if (cmd === LIBHMK_CMD.ANALOG_INFO_HD) {
          const offset = data[1];
          const count = Math.min(15, 61 - offset);
          rep[0] = LIBHMK_CMD.ANALOG_INFO_HD;
          for (let i = 0; i < count; i++) {
            const k = offset + i;
            const adc = 2000 - k * 5;
            const distUm = k === 16 ? 1234 : k * 10;
            const b = 1 + i * 4;
            rep[b] = adc & 0xff;
            rep[b + 1] = (adc >>> 8) & 0xff;
            rep[b + 2] = distUm & 0xff;
            rep[b + 3] = (distUm >>> 8) & 0xff;
          }
        } else {
          rep[0] = LIBHMK_CMD.UNKNOWN;
        }
        t.emitInput(rep);
      });
    };

    const client = new LibhmkClient(transport);
    const req = encodeSetActuationHdRange(0, 16, [sample]);
    expect(req.byteLength).toBe(8);
    expect(req[0]).toBe(0xf2);
    await client.setActuationHdRange(0, 16, [sample]);
    const readBack = await client.getActuationHdMap(0);
    expect(readBack).not.toBeNull();
    expect(readBack![16]).toEqual(sample);

    const analogHd = await client.getAnalogInfoHd(3.5);
    expect(analogHd).not.toBeNull();
    expect(analogHd![16].distanceUm).toBe(1234);
    expect(analogHd![16].mm).toBeCloseTo(1.234, 4);

    // Direct chunk decoder checks
    const repHd = new Uint8Array(64);
    repHd[0] = 0xf1;
    repHd[1] = packed & 0xff;
    repHd[2] = (packed >>> 8) & 0xff;
    repHd[3] = (packed >>> 16) & 0xff;
    repHd[4] = (packed >>> 24) & 0xff;
    const decChunk = decodeActuationHdChunk(repHd, 1);
    expect(decChunk.anyValid).toBe(true);
    expect(decChunk.entries[0]).toEqual(sample);

    const repAnalog = new Uint8Array(64);
    repAnalog[0] = 0xf3;
    repAnalog[1] = 0xd0;
    repAnalog[2] = 0x07; // adc = 2000
    repAnalog[3] = 0xe8;
    repAnalog[4] = 0x03; // distanceUm = 1000
    expect(decodeAnalogHdChunk(repAnalog, 60, 3.5)[0].distanceUm).toBe(1000);

    // Pre-v2.15 fallback: 0xFF returns null cleanly for both 0xF1 and 0xF3
    const legacyTransport = new MockHidTransport(64);
    legacyTransport.onSend = (_rid, _data, t) => {
      queueMicrotask(() => {
        const rep = new Uint8Array(64);
        rep[0] = LIBHMK_CMD.UNKNOWN;
        t.emitInput(rep);
      });
    };
    const legacyClient = new LibhmkClient(legacyTransport);
    expect(await legacyClient.getActuationHdMap(0)).toBeNull();
    expect(await legacyClient.getAnalogInfoHd(3.5)).toBeNull();
  });

  it('enforces PERF_FLAG_TOURNAMENT_SAFE (0x04), <= 4 distinct priority mux cap, and extended 0xEE v2.15 health', () => {
    expect(PERF_FLAGS.TOURNAMENT_SAFE).toBe(0x04);
    expect(PERF_FLAGS.MASK).toBe(0x07);
    expect(PERF_MAX_PRIORITY_MUXES).toBe(4);
    expect(HEALTH_EXT_WIRE_LEN).toBe(24);

    // Tournament Safe bit 2 encode/decode roundtrip
    const tourneyCfg = {
      antiTouch: false,
      hyperTachyon: true,
      tournamentSafe: true,
      priorityKeys: [16, 29, 30, 31], // WASD (3 muxes)
    };
    const payload = encodePerfConfigPayload(tourneyCfg);
    expect(payload[0]).toBe(0x06); // HYPER_TACHYON | TOURNAMENT_SAFE
    const repPerf = new Uint8Array(64);
    repPerf[0] = LIBHMK_CMD.GET_PERF_CONFIG;
    repPerf.set(payload, 1);
    expect(decodePerfConfigReply(repPerf)).toEqual(tourneyCfg);

    // 5-mux selection is blocked on encode & canAddPriorityKey, but tolerated on decode + trimmed cleanly
    const fiveMuxKeys = [16, 29, 30, 31, 56, 60]; // muxes {4, 0, 5, 3, 1} = 5 muxes
    expect(countPriorityMuxes(fiveMuxKeys)).toBe(5);
    expect(canAddPriorityKey([29, 30, 31, 56, 60], 16)).toBe(false);
    expect(() =>
      encodePerfConfigPayload({
        antiTouch: false,
        hyperTachyon: true,
        tournamentSafe: false,
        priorityKeys: fiveMuxKeys,
      }),
    ).toThrow(/mux/i);
    const trimmed = trimPriorityKeysToMaxMuxes(fiveMuxKeys);
    expect(countPriorityMuxes(trimmed)).toBe(4);

    // Extended 41-byte 0xEE v2.15 health decode (including negative i16 thermalSpanPpm)
    const repHealth = new Uint8Array(64);
    const dv = new DataView(repHealth.buffer);
    repHealth[0] = LIBHMK_CMD.GET_HEALTH;
    dv.setUint16(1, 3305, true); // vddaMv
    dv.setUint16(3, 2480, true); // pb0Adc
    dv.setUint16(5, 3050, true); // pa4Adc
    dv.setInt16(7, 365, true); // tempDeciC (36.5 C)
    dv.setUint16(9, 168, true); // sysclkMhz
    repHealth[11] = 0; // brownoutActive
    repHealth[12] = 15; // fwMinor = v2.15
    dv.setUint32(13, 987654, true); // frameSeq
    dv.setUint16(17, 19, true); // scanToUsbUs
    dv.setUint16(19, 7, true); // sofJitterUsX10 (0.7 us)
    dv.setUint16(21, 3285, true); // minVddaMv
    dv.setUint32(23, 1234, true); // wlEraseCount
    dv.setUint16(27, 2, true); // pvmBrownoutCount
    const flags =
      HEALTH_FEAT_FLAGS.ACT2_HD |
      HEALTH_FEAT_FLAGS.SOF_PHASE_LOCK |
      HEALTH_FEAT_FLAGS.TOURNAMENT_SAFE_AVAIL |
      HEALTH_FEAT_FLAGS.SOF_LOCKED_NOW |
      HEALTH_FEAT_FLAGS.TOURNAMENT_ACTIVE;
    dv.setUint32(29, flags, true); // fwFeatureFlags
    dv.setUint16(33, 3, true); // activePrioMuxes
    dv.setUint16(35, 32768, true); // vddaScaleQ15
    dv.setInt16(37, -480, true); // thermalSpanPpm (signed negative)
    dv.setUint16(39, 0, true); // reservedExt

    const h15 = decodeHealthReply(repHealth);
    expect(h15.fwMinor).toBe(15);
    expect(h15.ext).toEqual({
      scanToUsbUs: 19,
      sofJitterUsX10: 7,
      minVddaMv: 3285,
      wlEraseCount: 1234,
      pvmBrownoutCount: 2,
      fwFeatureFlags: flags,
      activePrioMuxes: 3,
      vddaScaleQ15: 32768,
      thermalSpanPpm: -480,
      reservedExt: 0,
    });
    expect(
      detectCustomReleaseVersion({
        version: 0x0108,
        rgb: {},
        keyCal: [],
        indicators: {},
        switchTypes: [],
        health: h15,
        perfConfig: tourneyCfg,
      }).releaseVersion,
    ).toBe('v2.15');

    // Pre-v2.15 17-byte reply (fwMinor: 14) omits `ext` cleanly
    const rep14 = repHealth.slice(0, 17);
    rep14[12] = 14;
    const h14 = decodeHealthReply(rep14);
    expect(h14.fwMinor).toBe(14);
    expect(h14.ext).toBeUndefined();
  });

  it('localPrefs uses neutral Profile 1..4 defaults and migrates untouched legacy defaults', () => {
    const def = createDefaultLocalPrefs();
    expect(def.profileNicknames).toEqual(['Profile 1', 'Profile 2', 'Profile 3', 'Profile 4']);
    expect(def.profileIcons).toEqual(['keyboard', 'keyboard', 'keyboard', 'keyboard']);

    // Exact untouched legacy tuple migrates cleanly
    const migrated = normalizeLocalPrefs({
      version: 1,
      profileNicknames: ['Esports FPS', 'Tachyon Pro', 'Typing Studio', 'Analog Racing'],
      profileIcons: ['crosshair', 'zap', 'keyboard', 'gamepad'],
    });
    expect(migrated.profileNicknames).toEqual(['Profile 1', 'Profile 2', 'Profile 3', 'Profile 4']);
    expect(migrated.profileIcons).toEqual(['keyboard', 'keyboard', 'keyboard', 'keyboard']);

    // User-customized nicknames are preserved untouched
    const custom = normalizeLocalPrefs({
      version: 1,
      profileNicknames: ['Valorant', 'Tachyon Pro', 'Typing Studio', 'Analog Racing'],
      profileIcons: ['target', 'zap', 'keyboard', 'gamepad'],
    });
    expect(custom.profileNicknames[0]).toBe('Valorant');
    expect(custom.profileIcons[0]).toBe('target');
  });
});
