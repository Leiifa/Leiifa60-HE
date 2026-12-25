import { describe, it, expect, beforeEach, vi } from 'vitest';
import {
  DemoController,
  LIBHMK_BACKUP_FORMAT_VERSION,
  LIBHMK_BACKUP_KIND,
  LIBHMK_CMD,
  LIBHMK_KC_SP_BOOT,
  LIBHMK_LIMITS,
  LibhmkClient,
  RGB_IND_FLAGS,
  addFnLayer,
  allocateMacroChain,
  applyDiff,
  backupProfileToStatus,
  buildLibhmkBackupFromProfiles,
  buildResetKeyCalPacket,
  canRedoDraft,
  canUndoDraft,
  changedRanges,
  commitDraft,
  computeDraftDiff,
  countUsedMacroNodes,
  createDefaultLocalPrefs,
  createDraft,
  decodeActuation,
  decodeAdvancedKey,
  decodeGamepadOptions,
  decodeMacroNode,
  decodeOptions,
  decodeRgbGlobalState,
  decodeRgbIndicators,
  decodeRgbLayer,
  deleteFnLayer,
  encodeActuation,
  encodeAdvancedKey,
  encodeGamepadOptions,
  encodeMacroNode,
  encodeOptions,
  encodeRgbGlobalState,
  encodeRgbIndicators,
  encodeRgbLayer,
  freeMacroChain,
  isFnLayerActive,
  mmToDistFor,
  parseAndValidateLibhmkBackup,
  readFullBackup,
  readMacroChain,
  redoDraft,
  restoreFullBackup,
  revertDraft,
  rgbPresetConfig,
  setKeysTravelMm,
  setProfileMeta,
  summarizeLibhmkBackup,
  undoDraft,
  updateDraft,
  validateAdvancedKeySpBoot,
  validateKeymapSpBoot,
  validateMacroNodeSpBoot,
  type HidTransport,
  type InputReportListener,
  type LibhmkActuation,
  type LibhmkAdvancedKey,
  type LibhmkGamepadOptions,
  type LibhmkMacroNode,
  type LibhmkRgbGlobalState,
  type LibhmkRgbIndicators,
  type LibhmkRgbLayer,
} from '../index';

class RecordingMockTransport implements HidTransport {
  readonly packetSize = 64;
  readonly vendorId = 0x373b;
  readonly productId = 0x1123;
  readonly productName = 'Mock MAD60 HE V2 (Write)';
  opened = true;
  readonly sent: Uint8Array[] = [];
  private readonly listeners = new Set<InputReportListener>();
  handler?: (req: Uint8Array) => Uint8Array | null;

  async open(): Promise<void> {
    this.opened = true;
  }

  async close(): Promise<void> {
    this.opened = false;
  }

  async sendReport(reportId: number, data: Uint8Array): Promise<void> {
    expect(reportId).toBe(0);
    expect(data.byteLength).toBe(64);
    const copy = new Uint8Array(data);
    this.sent.push(copy);
    const reply = this.handler ? this.handler(copy) : new Uint8Array(64).fill(0);
    if (reply) {
      if (!this.handler) reply[0] = copy[0];
      queueMicrotask(() => {
        for (const fn of [...this.listeners]) {
          fn(0, reply);
        }
      });
    }
  }

  addInputReportListener(listener: InputReportListener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
}

describe('libhmk binary write encoders/decoders (exact parity with src/libhmk.rs)', () => {
  it('round-trips LibhmkOptions preserving reserved bits', () => {
    const opts = decodeOptions(0b0000_1010_0000_0111);
    expect(opts.xinputEnabled).toBe(true);
    expect(opts.highPollingRateEnabled).toBe(true);
    expect(encodeOptions({ ...opts, xinputEnabled: false })).toBe(0b0000_1010_0000_0110);
  });

  it('round-trips Actuation wire encoding', () => {
    const act: LibhmkActuation = {
      actuationPoint: mmToDistFor(0.4, 4.0),
      rtDown: mmToDistFor(0.15, 4.0),
      rtUp: mmToDistFor(0.2, 4.0),
      continuous: true,
    };
    const wire = encodeActuation(act);
    expect(wire.byteLength).toBe(4);
    expect(decodeActuation(wire)).toEqual(act);
  });

  it('round-trips all 6 AdvancedKey variants (None, RS/SOCD, DKS, TapHold, Toggle, Macro)', () => {
    const cases: LibhmkAdvancedKey[] = [
      { layer: 0, key: 0, data: { kind: 'none' } },
      { layer: 0, key: 29, data: { kind: 'null_bind', secondaryKey: 31, behavior: 4, bottomOutPoint: 220 } },
      { layer: 0, key: 29, data: { kind: 'null_bind', secondaryKey: 31, behavior: 0, bottomOutPoint: 230 } },
      {
        layer: 0,
        key: 16,
        data: {
          kind: 'dks',
          keycodes: [0x18, 0x7c, 0, 0],
          bitmap: [0b10_00_00_01, 0b00_10_01_00, 0, 0],
          bottomOutPoint: 210,
        },
      },
      {
        layer: 1,
        key: 28,
        data: {
          kind: 'tap_hold',
          tapKeycode: 0x27,
          holdKeycode: 0x7b,
          tappingTerm: 185,
          holdOnOtherKeyPress: true,
        },
      },
      { layer: 0, key: 41, data: { kind: 'toggle', keycode: 0x7c, tappingTerm: 200 } },
      { layer: 0, key: 5, data: { kind: 'macro', head: 3 } },
    ];
    for (const ak of cases) {
      const wire = encodeAdvancedKey(ak);
      expect(wire.byteLength).toBe(LIBHMK_LIMITS.ADV_KEY_WIRE_LEN);
      expect(decodeAdvancedKey(wire)).toEqual(ak);
    }
  });

  it('round-trips MacroNode packed LE bitfield and GamepadOptions 4-point curve', () => {
    const n1: LibhmkMacroNode = { keycode: 0x02, action: 2, delay: 450, next: 7 };
    expect(decodeMacroNode(encodeMacroNode(n1))).toEqual(n1);
    const n2: LibhmkMacroNode = { keycode: 0x26, action: 3, delay: 8191, next: 0xff };
    expect(decodeMacroNode(encodeMacroNode(n2))).toEqual(n2);

    const gp: LibhmkGamepadOptions = {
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
    };
    const wire = encodeGamepadOptions(gp);
    expect(wire.byteLength).toBe(9);
    expect(decodeGamepadOptions(wire)).toEqual(gp);
  });

  it('round-trips RGB global state, RGB layer, and v2.09 Caps/Fn indicators (26 bytes w/ byte 1 padding)', () => {
    const st: LibhmkRgbGlobalState = {
      brightness: 170,
      brightnessUnlock: true,
      tachyonMode: true,
      presetId: 6,
      baseMode: 2,
      baseDir: 3,
      baseColorA: { r: 1, g: 2, b: 3 },
      baseColorB: { r: 250, g: 200, b: 100 },
    };
    expect(decodeRgbGlobalState(encodeRgbGlobalState(st))).toEqual(st);

    const layer: LibhmkRgbLayer = {
      fxType: 6,
      blend: 1,
      dir: 4,
      speed: 120,
      width: 48,
      opacity: 255,
      colorA: { r: 0, g: 255, b: 204 },
      colorB: { r: 255, g: 208, b: 0 },
    };
    expect(decodeRgbLayer(encodeRgbLayer(layer))).toEqual(layer);

    const ind: LibhmkRgbIndicators = {
      flags: RGB_IND_FLAGS.DEFAULT_FLAGS & ~RGB_IND_FLAGS.SHOW_IN_TACHYON,
      capsEnabled: true,
      fnEnabled: true,
      smartGroups: true,
      dimUnmapped: true,
      showInTachyon: false,
      activeProfileHighlight: true,
      capsColor: { r: 1, g: 2, b: 3 },
      fnLayerColors: [
        { r: 0, g: 212, b: 255 },
        { r: 192, g: 132, b: 252 },
        { r: 4, g: 5, b: 6 },
      ],
      groupNavColor: { r: 255, g: 196, b: 0 },
      groupFkeyColor: { r: 56, g: 189, b: 248 },
      groupMediaColor: { r: 52, g: 211, b: 153 },
      groupSysColor: { r: 192, g: 132, b: 252 },
    };
    const wire = encodeRgbIndicators(ind);
    expect(wire.byteLength).toBe(26);
    expect(wire[1]).toBe(0); // reserved padding byte
    expect(decodeRgbIndicators(wire)).toEqual(ind);
  });

  it('enforces SP_BOOT (0xD4) guards and calibration 0xE8 packet bounds', () => {
    const prev = new Array<number>(61).fill(0x01);
    prev[27] = LIBHMK_KC_SP_BOOT; // factory Fn Layer 1 '\'
    const okNext = [...prev];
    okNext[16] = 0x50;
    expect(() => validateKeymapSpBoot(prev, okNext)).not.toThrow();
    expect(() => validateKeymapSpBoot(null, okNext)).toThrow(/SP_BOOT/);

    const badNext = [...okNext];
    badNext[10] = LIBHMK_KC_SP_BOOT;
    expect(() => validateKeymapSpBoot(prev, badNext)).toThrow(/SP_BOOT/);

    expect(() =>
      validateAdvancedKeySpBoot({
        layer: 0,
        key: 5,
        data: { kind: 'dks', keycodes: [0x02, 0xd4, 0, 0], bitmap: [1, 1, 0, 0], bottomOutPoint: 200 },
      }),
    ).toThrow(/SP_BOOT/);
    expect(() =>
      validateAdvancedKeySpBoot({
        layer: 0,
        key: 5,
        data: { kind: 'tap_hold', tapKeycode: 0x27, holdKeycode: 0xd4, tappingTerm: 180, holdOnOtherKeyPress: false },
      }),
    ).toThrow(/SP_BOOT/);
    expect(() =>
      validateMacroNodeSpBoot({ keycode: 0xd4, action: 2, delay: 10, next: 0xff }),
    ).toThrow(/SP_BOOT/);

    const pkt = buildResetKeyCalPacket([42, 43, 44]);
    expect(Array.from(pkt)).toEqual([LIBHMK_CMD.RESET_KEY_CALIBRATION, 3, 42, 43, 44]);
    expect(buildResetKeyCalPacket(Array.from({ length: 61 }, (_, i) => i)).byteLength).toBe(63);
    expect(() => buildResetKeyCalPacket([])).toThrow();
    expect(() => buildResetKeyCalPacket([61])).toThrow();
  });

  it('mirrors all 8 RGB presets cleanly', () => {
    for (let pid = 0; pid < 8; pid++) {
      const cfg = rgbPresetConfig(pid, false);
      expect(cfg).not.toBeNull();
      expect(cfg!.rgb.presetId).toBe(pid);
    }
    expect(rgbPresetConfig(8, false)).toBeNull();
  });
});

describe('Draft engine: undo/redo/revert, minimal ranged diff, and applyDiff', () => {
  let demo: DemoController;

  beforeEach(() => {
    demo = new DemoController('custom');
  });

  it('splits changedRanges cleanly without touching unchanged items', () => {
    const oldArr = new Array<number>(20).fill(0);
    const newArr = [...oldArr];
    expect(changedRanges(oldArr, newArr, 14, (a, b) => a === b)).toEqual([]);

    newArr[7] = 1;
    newArr[15] = 2;
    newArr[16] = 3;
    expect(changedRanges(oldArr, newArr, 14, (a, b) => a === b)).toEqual([
      { start: 7, length: 1 },
      { start: 15, length: 2 },
    ]);

    const allOne = new Array<number>(20).fill(1);
    expect(changedRanges(oldArr, allOne, 6, (a, b) => a === b)).toEqual([
      { start: 0, length: 6 },
      { start: 6, length: 6 },
      { start: 12, length: 6 },
      { start: 18, length: 2 },
    ]);
  });

  it('supports undo, redo, slider mergeIntoLast, revert (undoable), and commitDraft', () => {
    const live = demo.getStatus();
    let state = createDraft(live);
    expect(canUndoDraft(state)).toBe(false);
    expect(computeDraftDiff(state.live, state.draft).isDirty).toBe(false);

    // Edit 1: change W (16) actuation
    state = updateDraft(
      state,
      (d) => {
        d.actuation[16].actuationPoint = 64;
      },
      'Set W actuation',
    );
    expect(canUndoDraft(state)).toBe(true);
    expect(canRedoDraft(state)).toBe(false);

    // Slider drag coalescing (mergeIntoLast keeps 1 undo entry)
    state = updateDraft(
      state,
      (d) => {
        d.actuation[16].actuationPoint = 96;
      },
      'Set W actuation',
      { mergeIntoLast: true },
    );
    expect(state.past).toHaveLength(1);
    expect(state.draft.actuation[16].actuationPoint).toBe(96);

    // Edit 2: toggle Caps Lock indicator
    state = updateDraft(
      state,
      (d) => {
        if (d.indicators) d.indicators.capsEnabled = false;
      },
      'Disable Caps indicator',
    );
    expect(state.past).toHaveLength(2);

    // Undo -> Edit 2 undone
    state = undoDraft(state);
    expect(state.draft.indicators?.capsEnabled).toBe(true);
    expect(state.draft.actuation[16].actuationPoint).toBe(96);
    expect(canRedoDraft(state)).toBe(true);

    // Redo -> Edit 2 restored
    state = redoDraft(state);
    expect(state.draft.indicators?.capsEnabled).toBe(false);

    // Revert -> matches live, and Revert itself can be undone
    state = revertDraft(state);
    expect(computeDraftDiff(state.live, state.draft).isDirty).toBe(false);
    state = undoDraft(state);
    expect(computeDraftDiff(state.live, state.draft).isDirty).toBe(true);

    // Commit -> clears dirty & history
    state = commitDraft(state, state.draft);
    expect(computeDraftDiff(state.live, state.draft).isDirty).toBe(false);
    expect(canUndoDraft(state)).toBe(false);
  });

  it('computes dirtyKeys, dirtyTabs, plain-English changes, and minimal ranged ops for applyDiff', async () => {
    const transport = new RecordingMockTransport();
    const client = new LibhmkClient(transport);
    const live = demo.getStatus();

    const state = updateDraft(
      createDraft(live),
      (d) => {
        // Change key W (16) and key D (31) — disjoint ranges -> 2 minimal packets!
        d.actuation[16].actuationPoint = mmToDistFor(1.2, 4.0);
        d.actuation[31].actuationPoint = mmToDistFor(1.2, 4.0);
        // Toggle polling rate
        d.options.highPollingRateEnabled = false;
        // Disable Caps Lock indicator
        if (d.indicators) d.indicators.capsEnabled = false;
      },
      'Batch edit',
    );

    const diff = computeDraftDiff(state.live, state.draft);
    expect(diff.isDirty).toBe(true);
    expect(diff.dirtyKeys.has(16)).toBe(true);
    expect(diff.dirtyKeys.has(31)).toBe(true);
    expect(diff.dirtyKeys.size).toBe(2);
    expect(diff.dirtyTabs.has('actuation')).toBe(true);
    expect(diff.dirtyTabs.has('settings')).toBe(true);
    expect(diff.dirtyTabs.has('lighting')).toBe(true);
    expect(diff.changes.some((c) => c.text.includes('W, D'))).toBe(true);
    expect(diff.changes.some((c) => c.text.includes('Caps Lock Indicator disabled'))).toBe(true);

    // Minimal ops: 1 set_options + 2 disjoint set_actuation_range + 1 set_rgb_indicators = 4 packets total!
    expect(diff.ops).toHaveLength(4);

    const progressSteps: number[] = [];
    const res = await applyDiff(client, state.live, state.draft, (p) => {
      progressSteps.push(p.current);
    });
    expect(res.appliedOps).toBe(4);
    expect(progressSteps).toEqual([1, 2, 3, 4]);
    expect(transport.sent).toHaveLength(4);
    expect(transport.sent[0][0]).toBe(LIBHMK_CMD.SET_OPTIONS);
    expect(transport.sent[1][0]).toBe(LIBHMK_CMD.SET_ACTUATION_HD);
    expect(transport.sent[1][2]).toBe(16); // offset 16
    expect(transport.sent[1][3]).toBe(1); // length 1
    expect(transport.sent[2][0]).toBe(LIBHMK_CMD.SET_ACTUATION_HD);
    expect(transport.sent[2][2]).toBe(31); // offset 31
    expect(transport.sent[2][3]).toBe(1); // length 1
    expect(transport.sent[3][0]).toBe(LIBHMK_CMD.RGB_SET_INDICATORS);
  });

  it('allocates, reads, and frees 128-node macro chains and manages Fn layers cleanly', () => {
    const status = demo.getStatus();
    expect(countUsedMacroNodes(status.macros)).toBe(0);

    const head = allocateMacroChain(status.macros, [
      { keycode: 0x02, action: 2, delay: 25 },
      { keycode: 0x03, action: 2, delay: 0 },
    ]);
    expect(head).toBe(0);
    expect(countUsedMacroNodes(status.macros)).toBe(2);
    expect(readMacroChain(status.macros, head)).toEqual([
      { keycode: 0x02, action: 2, delay: 25 },
      { keycode: 0x03, action: 2, delay: 0 },
    ]);

    freeMacroChain(status.macros, head);
    expect(countUsedMacroNodes(status.macros)).toBe(0);

    expect(isFnLayerActive(status, 2)).toBe(false);
    addFnLayer(status, 2, 58); // Menu -> Fn L2
    status.keymaps[2][16] = 0x50;
    expect(isFnLayerActive(status, 2)).toBe(true);

    deleteFnLayer(status, 2);
    expect(status.keymaps[0][58]).toBe(0x00);
    expect(status.keymaps[2][16]).toBe(0x01);
  });

  it('deleteFnLayer frees onboard macro nodes linked to macro slots on the deleted layer only', () => {
    const status = demo.getStatus();
    const headL0 = allocateMacroChain(status.macros, [
      { keycode: 0x02, action: 2, delay: 10 },
      { keycode: 0x03, action: 2, delay: 0 },
    ]);
    const headL2 = allocateMacroChain(status.macros, [
      { keycode: 0x04, action: 2, delay: 15 },
      { keycode: 0x05, action: 2, delay: 15 },
      { keycode: 0x06, action: 2, delay: 0 },
    ]);
    status.advancedKeys[1] = { layer: 0, key: 15, data: { kind: 'macro', head: headL0 } };
    status.advancedKeys[2] = { layer: 2, key: 16, data: { kind: 'macro', head: headL2 } };
    expect(countUsedMacroNodes(status.macros)).toBe(5);

    deleteFnLayer(status, 2);

    // Layer 2 macro slot cleared and its 3 nodes freed; Layer 0 macro slot & 2 nodes intact
    expect(status.advancedKeys[2].data.kind).toBe('none');
    expect(status.advancedKeys[1].data).toEqual({ kind: 'macro', head: headL0 });
    expect(countUsedMacroNodes(status.macros)).toBe(2);
    expect(readMacroChain(status.macros, headL0)).toHaveLength(2);
    expect(readMacroChain(status.macros, headL2)).toEqual([]);
  });

  it('validates SP_BOOT (0xD4) in backup keymaps and keeps computeDraftDiff crash-safe while applyDiff rejects SP_BOOT', async () => {
    const backup = demo.readFullBackup();

    // Factory Fn1 '\' (layer 1, key 27) is allowed
    const factoryOk = JSON.parse(JSON.stringify(backup));
    factoryOk.profiles[0].keymaps[1][27] = LIBHMK_KC_SP_BOOT;
    expect(parseAndValidateLibhmkBackup(factoryOk).ok).toBe(true);

    // Unauthorized SP_BOOT at any other keymap position is rejected
    const badPos = JSON.parse(JSON.stringify(backup));
    badPos.profiles[0].keymaps[0][10] = LIBHMK_KC_SP_BOOT;
    const badRes = parseAndValidateLibhmkBackup(badPos);
    expect(badRes.ok).toBe(false);
    expect(badRes.errors.some((e) => e.includes('SP_BOOT'))).toBe(true);

    // computeDraftDiff must not throw during React render even if draft contains SP_BOOT,
    // while applyDiff strictly rejects writing it
    const live = demo.getStatus();
    const tainted = demo.getStatus();
    tainted.keymaps[0][10] = LIBHMK_KC_SP_BOOT;
    expect(() => computeDraftDiff(live, tainted)).not.toThrow();

    const transport = new RecordingMockTransport();
    const client = new LibhmkClient(transport);
    await expect(applyDiff(client, live, tainted)).rejects.toThrow(/SP_BOOT/);
    expect(transport.sent).toHaveLength(0);
  });

  it('sends calibration commands 0x04, 0x0F, 0xE8 with exclusive lock on LibhmkClient', async () => {
    const transport = new RecordingMockTransport();
    const client = new LibhmkClient(transport);

    await client.recalibrate();
    await client.saveCalibrationThreshold();
    const supported = await client.resetKeyCalibration([16, 29, 30, 31]);

    expect(supported).toBe(true);
    expect(transport.sent[0][0]).toBe(LIBHMK_CMD.RECALIBRATE);
    expect(transport.sent[1][0]).toBe(LIBHMK_CMD.SAVE_CALIBRATION_THRESHOLD);
    expect(Array.from(transport.sent[2].slice(0, 6))).toEqual([
      LIBHMK_CMD.RESET_KEY_CALIBRATION,
      4,
      16,
      29,
      30,
      31,
    ]);
  });
});

describe('4-Profile LibhmkBackup round-trip, DemoController editing, and localPrefs', () => {
  it('exports, validates, summarizes, and restores a 4-profile LibhmkBackup with local_prefs', async () => {
    const demo = new DemoController('custom');
    let prefs = createDefaultLocalPrefs();
    prefs = setProfileMeta(prefs, 0, { nickname: 'Valorant Main', icon: 'target' });
    prefs = setKeysTravelMm(prefs, [16, 29, 30, 31], 3.4, 3);

    // Edit DemoController in-memory via applyDiff
    const live = demo.getStatus();
    const edited = updateDraft(createDraft(live), (d) => {
      d.actuation[16].actuationPoint = mmToDistFor(0.25, 4.0);
    });
    await applyDiff(demo, edited.live, edited.draft);
    expect(demo.getStatus().actuation[16].actuationPoint).toBe(mmToDistFor(0.25, 4.0));

    // Export 4-profile backup
    const backup = demo.readFullBackup(prefs);
    expect(backup.format_version).toBe(LIBHMK_BACKUP_FORMAT_VERSION);
    expect(backup.kind).toBe(LIBHMK_BACKUP_KIND);
    expect(backup.profiles).toHaveLength(4);
    expect(backup.local_prefs?.profileNicknames[0]).toBe('Valorant Main');
    expect(backup.local_prefs?.switchTravelMm[16]).toBe(3.4);

    // JSON round-trip & validation
    const json = JSON.stringify(backup, null, 2);
    const validation = parseAndValidateLibhmkBackup(json);
    expect(validation.ok).toBe(true);
    expect(validation.errors).toEqual([]);
    expect(validation.summary).toContain('Profile P1 active (4 profiles)');
    expect(summarizeLibhmkBackup(validation.backup!)).toContain('RT keys');

    // Reject malformed backup (non-monotonic gamepad curve & SP_BOOT injection)
    const badCurve = JSON.parse(json);
    badCurve.profiles[0].gamepad_options.analog_curve = [
      [50, 0],
      [50, 85],
      [170, 170],
      [245, 255],
    ];
    expect(parseAndValidateLibhmkBackup(badCurve).ok).toBe(false);

    const badBoot = JSON.parse(json);
    badBoot.macros[0] = { keycode: 0xd4, action: 2, delay: 10, next: 0xff };
    expect(parseAndValidateLibhmkBackup(badBoot).ok).toBe(false);

    // Reset profile 0 in demo, then restore full backup -> value returns!
    await demo.resetProfile(0);
    expect(demo.getStatus().actuation[16].actuationPoint).not.toBe(mmToDistFor(0.25, 4.0));
    const restored = demo.restoreFullBackup(json);
    expect(restored.actuation[16].actuationPoint).toBe(mmToDistFor(0.25, 4.0));

    // Converting a single profile into draft status
    const p2Draft = backupProfileToStatus(validation.backup!, 1, restored);
    expect(p2Draft.profile).toBe(1);
    expect(p2Draft.actuation).toHaveLength(61);
  });

  it('simulates guided key calibration (0xE8 -> bottom-out -> 0x0F) in DemoController', async () => {
    vi.useFakeTimers();
    try {
      const demo = new DemoController('custom');
      await demo.resetKeyCalibration([16]);
      expect(demo.getStatus().keyCal?.[16].isSaved).toBe(false);
      expect(demo.getStatus().keyCal?.[16].needsCalibration).toBe(true);

      demo.start({ attachKeyboard: false, intervalMs: 10 });
      demo.setKeyPressed(16, true, 4.0);
      vi.advanceTimersByTime(100);
      demo.stop();

      expect(demo.getStatus().keyCal?.[16].liveSpan).toBeGreaterThanOrEqual(1200);
      await demo.saveCalibrationThreshold();
      expect(demo.getStatus().keyCal?.[16].isSaved).toBe(true);
      expect(demo.getStatus().keyCal?.[16].needsCalibration).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it('readFullBackup & restoreFullBackup work over mock 64B HID transport', async () => {
    const demo = new DemoController('custom');
    const allProfiles = demo.getAllProfileStatuses();

    const transport = new RecordingMockTransport();
    transport.handler = (req) => {
      const cmd = req[0];
      const rep = new Uint8Array(64);
      rep[0] = cmd;
      switch (cmd) {
        case LIBHMK_CMD.FIRMWARE_VERSION:
          rep[1] = 0x09;
          rep[2] = 0x02;
          break;
        case LIBHMK_CMD.GET_PROFILE:
          rep[1] = 0;
          break;
        case LIBHMK_CMD.GET_OPTIONS:
          rep[1] = 0x04;
          break;
        case LIBHMK_CMD.GET_KEYMAP: {
          const p = req[1];
          const l = req[2];
          rep.set(allProfiles[p].keymaps[l], 1);
          break;
        }
        case LIBHMK_CMD.GET_ACTUATION_MAP: {
          const p = req[1];
          const off = req[2];
          const cnt = Math.min(15, 61 - off);
          for (let i = 0; i < cnt; i++) {
            rep.set(encodeActuation(allProfiles[p].actuation[off + i]), 1 + i * 4);
          }
          break;
        }
        case LIBHMK_CMD.GET_ADVANCED_KEYS: {
          const p = req[1];
          const off = req[2] | (req[3] << 8);
          const raw = new Uint8Array(32 * 12);
          for (let s = 0; s < 32; s++) raw.set(encodeAdvancedKey(allProfiles[p].advancedKeys[s]), s * 12);
          const n = Math.min(60, raw.length - off);
          rep[1] = n;
          rep.set(raw.subarray(off, off + n), 2);
          break;
        }
        case LIBHMK_CMD.GET_MACROS: {
          const p = req[1];
          const off = req[2] | (req[3] << 8);
          const raw = new Uint8Array(128 * 4);
          for (let m = 0; m < 128; m++) raw.set(encodeMacroNode(allProfiles[p].macros[m]), m * 4);
          const n = Math.min(60, raw.length - off);
          rep[1] = n;
          rep.set(raw.subarray(off, off + n), 2);
          break;
        }
        case LIBHMK_CMD.GET_GAMEPAD_BUTTONS:
          rep.set(allProfiles[req[1]].gamepadButtons, 1);
          break;
        case LIBHMK_CMD.GET_GAMEPAD_OPTIONS:
          rep.set(encodeGamepadOptions(allProfiles[req[1]].gamepadOptions), 1);
          break;
        case LIBHMK_CMD.RGB_GET_STATE:
          rep.set(encodeRgbGlobalState(allProfiles[0].rgb!), 1);
          break;
        case LIBHMK_CMD.RGB_GET_LAYER:
          rep.set(encodeRgbLayer(allProfiles[0].rgbLayers[req[1]]), 1);
          break;
        case LIBHMK_CMD.RGB_GET_PER_KEY: {
          const off = req[1];
          const cnt = req[2];
          for (let i = 0; i < cnt; i++) {
            const c = allProfiles[0].rgbPerKey[off + i];
            rep[1 + i * 3] = c.r;
            rep[2 + i * 3] = c.g;
            rep[3 + i * 3] = c.b;
          }
          break;
        }
        case LIBHMK_CMD.RGB_GET_INDICATORS:
          rep.set(encodeRgbIndicators(allProfiles[0].indicators!), 1);
          break;
      }
      return rep;
    };

    const client = new LibhmkClient(transport);
    const exported = await readFullBackup(client);
    expect(exported.profiles).toHaveLength(4);
    expect(exported.firmware_version).toBe(0x0209);
    expect(parseAndValidateLibhmkBackup(exported).ok).toBe(true);

    // Mutate one key on Profile 3 in exported backup and verify restoreFullBackup writes ONLY that change
    const modified = buildLibhmkBackupFromProfiles(allProfiles, 0);
    modified.profiles[2].actuation[16].actuation_point = 42;
    transport.sent.length = 0;

    await restoreFullBackup(client, modified);
    const writeCmds = transport.sent.filter((pkt) => pkt[0] === LIBHMK_CMD.SET_ACTUATION_MAP);
    expect(writeCmds).toHaveLength(1);
    expect(writeCmds[0][1]).toBe(2); // profile 2 (P3)
    expect(writeCmds[0][2]).toBe(16); // offset 16
    expect(writeCmds[0][3]).toBe(1); // length 1
    expect(writeCmds[0][4]).toBe(42); // new actuation_point
  });

  it('restoreFullBackup completes without deadlock when switch_types differ (0xED write inside exclusive lock)', async () => {
    const demo = new DemoController('custom');
    const allProfiles = demo.getAllProfileStatuses();
    const liveSwitchTypes = new Array<number>(61).fill(4);

    const transport = new RecordingMockTransport();
    transport.handler = (req) => {
      const cmd = req[0];
      const rep = new Uint8Array(64);
      rep[0] = cmd;
      switch (cmd) {
        case LIBHMK_CMD.FIRMWARE_VERSION:
          rep[1] = 0x08;
          rep[2] = 0x01;
          break;
        case LIBHMK_CMD.GET_PROFILE:
          rep[1] = 0;
          break;
        case LIBHMK_CMD.GET_OPTIONS:
          rep[1] = 0x04;
          break;
        case LIBHMK_CMD.GET_KEYMAP:
          rep.set(allProfiles[req[1]].keymaps[req[2]], 1);
          break;
        case LIBHMK_CMD.GET_ACTUATION_MAP: {
          const p = req[1];
          const off = req[2];
          const cnt = Math.min(15, 61 - off);
          for (let i = 0; i < cnt; i++) {
            rep.set(encodeActuation(allProfiles[p].actuation[off + i]), 1 + i * 4);
          }
          break;
        }
        case LIBHMK_CMD.GET_ADVANCED_KEYS: {
          const p = req[1];
          const off = req[2] | (req[3] << 8);
          const raw = new Uint8Array(32 * 12);
          for (let s = 0; s < 32; s++) raw.set(encodeAdvancedKey(allProfiles[p].advancedKeys[s]), s * 12);
          const n = Math.min(60, raw.length - off);
          rep[1] = n;
          rep.set(raw.subarray(off, off + n), 2);
          break;
        }
        case LIBHMK_CMD.GET_MACROS: {
          const p = req[1];
          const off = req[2] | (req[3] << 8);
          const raw = new Uint8Array(128 * 4);
          for (let m = 0; m < 128; m++) raw.set(encodeMacroNode(allProfiles[p].macros[m]), m * 4);
          const n = Math.min(60, raw.length - off);
          rep[1] = n;
          rep.set(raw.subarray(off, off + n), 2);
          break;
        }
        case LIBHMK_CMD.GET_GAMEPAD_BUTTONS:
          rep.set(allProfiles[req[1]].gamepadButtons, 1);
          break;
        case LIBHMK_CMD.GET_GAMEPAD_OPTIONS:
          rep.set(encodeGamepadOptions(allProfiles[req[1]].gamepadOptions), 1);
          break;
        case LIBHMK_CMD.RGB_GET_STATE:
          rep.set(encodeRgbGlobalState(allProfiles[0].rgb!), 1);
          break;
        case LIBHMK_CMD.RGB_GET_LAYER:
          rep.set(encodeRgbLayer(allProfiles[0].rgbLayers[req[1]]), 1);
          break;
        case LIBHMK_CMD.RGB_GET_PER_KEY: {
          const off = req[1];
          const cnt = req[2];
          for (let i = 0; i < cnt; i++) {
            const c = allProfiles[0].rgbPerKey[off + i];
            rep[1 + i * 3] = c.r;
            rep[2 + i * 3] = c.g;
            rep[3 + i * 3] = c.b;
          }
          break;
        }
        case LIBHMK_CMD.RGB_GET_INDICATORS:
          rep.set(encodeRgbIndicators(allProfiles[0].indicators!), 1);
          break;
        case LIBHMK_CMD.GET_SWITCH_TYPES:
          rep.set(liveSwitchTypes, 1);
          break;
        case LIBHMK_CMD.SET_SWITCH_TYPES:
          for (let i = 0; i < 61; i++) liveSwitchTypes[i] = req[1 + i];
          rep[1] = 0;
          break;
        case LIBHMK_CMD.GET_HEALTH:
          rep[0] = LIBHMK_CMD.UNKNOWN;
          break;
        case LIBHMK_CMD.GET_PERF_CONFIG:
          rep[0] = LIBHMK_CMD.UNKNOWN;
          break;
      }
      return rep;
    };

    const client = new LibhmkClient(transport);
    const modified = buildLibhmkBackupFromProfiles(allProfiles, 0);
    modified.switch_types = new Array<number>(61).fill(4);
    modified.switch_types[16] = 3; // W -> Magnetic Jade (3.4 mm)
    modified.switch_types[29] = 5; // A -> Hejin Amber (4.0 mm)
    modified.switch_types[30] = 10; // Invalid stock ID -> sanitized to 4

    const restored = await restoreFullBackup(client, modified);
    const swWrites = transport.sent.filter((pkt) => pkt[0] === LIBHMK_CMD.SET_SWITCH_TYPES);
    expect(swWrites).toHaveLength(1);
    expect(swWrites[0][1 + 16]).toBe(3);
    expect(swWrites[0][1 + 29]).toBe(5);
    expect(swWrites[0][1 + 30]).toBe(4);
    expect(restored.switchTypes?.[16]).toBe(3);
    expect(restored.switchTypes?.[29]).toBe(5);
    expect(restored.switchTypes?.[30]).toBe(4);
  });

  it('diffs, applies, and backs up v2.14 perfConfig (Anti-Touch & Hyper-Tachyon) including key indices > 52', async () => {
    const demo = new DemoController('custom');
    const live = demo.getStatus();

    const edited = updateDraft(
      createDraft(live),
      (d) => {
        if (!d.perfConfig) return;
        d.perfConfig.antiTouch = true;
        d.perfConfig.hyperTachyon = true;
        d.perfConfig.priorityKeys = [37, 39, 56, 60]; // L, ', Space, Fn (includes bits > 52!)
      },
      'Enable Anti-Touch & Hyper-Tachyon',
    );
    const diff = computeDraftDiff(edited.live, edited.draft);
    expect(diff.isDirty).toBe(true);
    expect(diff.dirtyTabs.has('actuation')).toBe(true);
    expect(diff.dirtyKeys.has(56)).toBe(true);
    expect(diff.dirtyKeys.has(60)).toBe(true);
    expect(diff.ops.some((o) => o.kind === 'set_perf_config')).toBe(true);
    expect(diff.changes.some((c) => c.area === 'perf')).toBe(true);

    const transport = new RecordingMockTransport();
    const client = new LibhmkClient(transport);
    await applyDiff(client, edited.live, edited.draft);
    const perfWrites = transport.sent.filter((p) => p[0] === LIBHMK_CMD.SET_PERF_CONFIG);
    expect(perfWrites).toHaveLength(1);
    expect(perfWrites[0][1]).toBe(0x03); // ANTI_TOUCH | HYPER_TACHYON

    // Demo apply + backup JSON round-trip preserves exact >52-bit key indices
    await applyDiff(demo, edited.live, edited.draft);
    const backup = demo.readFullBackup();
    expect(backup.perf_config?.anti_touch).toBe(true);
    expect(backup.perf_config?.hyper_tachyon).toBe(true);
    expect(backup.perf_config?.priority_keys).toEqual([37, 39, 56, 60]);
    expect(typeof backup.perf_config?.priority_key_mask).toBe('string');

    const json = JSON.stringify(backup);
    const validated = parseAndValidateLibhmkBackup(json);
    expect(validated.ok).toBe(true);

    await demo.setPerfConfig({ antiTouch: false, hyperTachyon: false, tournamentSafe: false, priorityKeys: [] });
    const restored = demo.restoreFullBackup(json);
    expect(restored.perfConfig).toEqual({
      antiTouch: true,
      hyperTachyon: true,
      tournamentSafe: false,
      priorityKeys: [37, 39, 56, 60],
    });
  });

  it('diffs, applies, and backs up v2.15 ACT2 0.01 mm actuation (0xF2) and Tournament Safe Mode (0x04)', async () => {
    const demo = new DemoController('custom');
    const live = demo.getStatus();
    expect(live.actuationHd).toHaveLength(61);

    const edited = updateDraft(
      createDraft(live),
      (d) => {
        if (d.actuationHd) {
          // 0.35 mm actuation (70 * 5 um), 0.07 mm RT down (14 * 5 um), 0.09 mm RT up (18 * 5 um)
          d.actuationHd[16] = { act5um: 70, rtDown5um: 14, rtUp5um: 18, continuous: true };
        }
        if (d.perfConfig) {
          d.perfConfig.tournamentSafe = true;
        }
      },
      'Set 0.35 mm HD actuation and Tournament Safe Mode',
    );
    const diff = computeDraftDiff(edited.live, edited.draft);
    expect(diff.isDirty).toBe(true);
    expect(diff.ops.some((o) => o.kind === 'set_actuation_hd_range')).toBe(true);
    expect(diff.ops.some((o) => o.kind === 'set_actuation_range')).toBe(false);
    expect(diff.changes.some((c) => c.text.includes('0.35 mm'))).toBe(true);
    expect(diff.changes.some((c) => c.text.includes('Tournament Safe Mode: ON'))).toBe(true);

    const transport = new RecordingMockTransport();
    const client = new LibhmkClient(transport);
    await applyDiff(client, edited.live, edited.draft);
    const hdWrites = transport.sent.filter((p) => p[0] === LIBHMK_CMD.SET_ACTUATION_HD);
    expect(hdWrites).toHaveLength(1);
    expect(hdWrites[0][1]).toBe(0); // profile 0
    expect(hdWrites[0][2]).toBe(16); // offset 16
    expect(hdWrites[0][3]).toBe(1); // len 1

    const perfWrites = transport.sent.filter((p) => p[0] === LIBHMK_CMD.SET_PERF_CONFIG);
    expect(perfWrites).toHaveLength(1);
    expect(perfWrites[0][1] & 0x04).toBe(0x04); // PERF_FLAG_TOURNAMENT_SAFE

    // Demo apply + JSON backup roundtrip preserves exact 0.005 mm ACT2 & tournament_safe
    await applyDiff(demo, edited.live, edited.draft);
    const backup = demo.readFullBackup();
    expect(backup.profiles[0].actuation_hd?.[16]).toEqual({
      act_5um: 70,
      rt_down_5um: 14,
      rt_up_5um: 18,
      continuous: true,
    });
    expect(backup.perf_config?.tournament_safe).toBe(true);
    const validated = parseAndValidateLibhmkBackup(JSON.stringify(backup));
    expect(validated.ok).toBe(true);
    expect(validated.summary).toContain('Tournament Safe');

    await demo.setPerfConfig({ antiTouch: false, hyperTachyon: false, tournamentSafe: false, priorityKeys: [] });
    const restored = demo.restoreFullBackup(JSON.stringify(backup));
    expect(restored.actuationHd?.[16]).toEqual({
      act5um: 70,
      rtDown5um: 14,
      rtUp5um: 18,
      continuous: true,
    });
    expect(restored.perfConfig?.tournamentSafe).toBe(true);
    demo.dispose();
  });
});
