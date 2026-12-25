import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import {
  BOOT_PID,
  BlockedV1DeviceError,
  DemoController,
  HidCommandQueue,
  IAP_PACKET_SIZE,
  LIBHMK_KC_SP_BOOT,
  LIBHMK_PACKET_SIZE,
  LibhmkClient,
  OFFICIAL_STOCK_CDN_URL,
  STOCK_PACKET_SIZE,
  STOCK_PID,
  WebHidTransport,
  applyDiff,
  backupProfileToStatus,
  canRedoDraft,
  canUndoDraft,
  cloneLibhmkStatus,
  commitDraft,
  computeDraftDiff,
  createDemoStockBackup,
  createDraft,
  distToMmFor,
  getKeyTravelMm,
  isWebHidSupported,
  loadLocalPrefs,
  normalizeLocalPrefs,
  readFullBackup,
  redoDraft,
  requestKeyboardDevice,
  restoreFullBackup,
  revertDraft,
  sanitizeSwitchType,
  saveLocalPrefs,
  setKeysTravelMm,
  setProfileMeta,
  subscribeHidEvents,
  undoDraft,
  updateDraft,
  updateLocalPrefs,
  type AnalogKeySample,
  type ApplyDiffProgress,
  type ApplyDiffResult,
  type ConnectableMode,
  type DeviceMode,
  type DraftDiffResult,
  type DraftState,
  type LibhmkBackup,
  type LibhmkStatus,
  type StudioDirtyTab,
  type StudioLocalPrefs,
  type SwitchTravelMm,
} from '@/hid';
import {
  flashFirmwareIap,
  verifyFirmwareImage,
  type IapFlashProgress,
  type IapFlashResult,
  type IapVerifyResult,
  type VerifyFirmwareOptions,
} from '@/iap';
import {
  dumpStockBackup,
  importStockBackup,
  rebootStockToBootloader,
  resetStockToFactory,
  type StockBackupJson,
  type StockImportResult,
  type StockImportSectionId,
  type StockProgress,
} from '@/stock';
import { KEY_COUNT } from '@/layout/keys61';
import {
  COLORS,
  applyAccentCssVars,
  saveAccent,
  type BoardFinishId,
} from '@/theme/tokens';
import type { ToastItem } from '@/components/ui';
import type { KeyClickModifiers } from '@/components/Keyboard61';

export type StudioTab =
  | 'quick'
  | 'actuation'
  | 'switches'
  | 'lighting'
  | 'remap'
  | 'advanced'
  | 'gamepad'
  | 'settings'
  | 'help'
  | 'firmware';

export interface FirmwareManifest {
  schemaVersion: number;
  device: {
    name: string;
    mcu: string;
    vid: string;
    stockPid: string;
    customPid: string;
    bootloaderPid: string;
    dfuVid: string;
    dfuPid: string;
  };
  custom: {
    version: string;
    file: string;
    size: number;
    pages: number;
    sha256: string;
    releaseNotes: string;
  };
  stock: {
    version: string;
    officialDownloadUrl: string;
    expectedSha256Prefix: string;
    expectedSha256?: string;
    expectedSize: number;
    pages: number;
    notes: string;
  };
}

export const FALLBACK_MANIFEST: FirmwareManifest = {
  schemaVersion: 1,
  device: {
    name: 'MADLIONS MAD60 HE V2 Ultra',
    mcu: 'AT32F405RCT7',
    vid: '0x373B',
    stockPid: '0x1122',
    customPid: '0x1123',
    bootloaderPid: '0x210D',
    dfuVid: '0x2E3C',
    dfuPid: '0xDF11',
  },
  custom: {
    version: 'v2.14',
    file: '/firmware/mad60he-v2-stage4-rgb-iap.bin',
    size: 59626,
    pages: 30,
    sha256: '5220D116C90D10D6B4B568DD53B6AE57248B55A9E6355B21E57A5C0FBB2624A8',
    releaseNotes:
      'LeiifaMLv2 v2.14 moves the Hall-effect scan loop and DMA ISR into SRAM for zero-jitter timing, uses 16 µs full-fidelity mux settling (97.9–99.9% true full travel on every key at ~4.55 kHz full-board), adds a 3-sample median rest spike killer with silent idle __WFI() sleep, adds toggleable False-Touch Prevention (smooth rest shield vs true 0.10 mm gaming response), and introduces Hyper-Tachyon Priority Keys (12–21 kHz interleaved scanning on up to 8 chosen keys automatically while Tachyon Mode is ON — keeping Static RGB lit for dark rooms).',
  },
  stock: {
    version: 'HE 1.01',
    officialDownloadUrl: OFFICIAL_STOCK_CDN_URL,
    expectedSha256Prefix: '6e7a8ddb',
    expectedSha256:
      '6E7A8DDB4CDFA0798D9AD3060FD60337CDB41596906E187705D4A49B25D5C6EA',
    expectedSize: 78742,
    pages: 39,
    notes:
      'Official MADLIONS/ATK Stock HE 1.01 firmware (never redistributed by Leiifa60 HE Web). Download from the official CDN link and verify locally before flashing.',
  },
};

export interface VerifiedLocalBin {
  fileName: string;
  bytes: Uint8Array;
  result: IapVerifyResult;
}

export interface CalibrationSession {
  readonly active: boolean;
  readonly targets: readonly number[];
  readonly pressed: ReadonlySet<number>;
  readonly startedAt: number;
}

export type ConnectionSource = 'disconnected' | 'webhid' | 'demo';

const EMPTY_DIFF: DraftDiffResult = {
  isDirty: false,
  changeCount: 0,
  dirtyKeys: new Set<number>(),
  dirtyTabs: new Set<StudioDirtyTab>(),
  dirtyLayers: [false, false, false, false],
  changes: [],
  ops: [],
};

const ZERO_DEPTHS: readonly number[] = new Array<number>(KEY_COUNT).fill(0);
const WASD_INDICES: readonly number[] = [16, 29, 30, 31];
const MULTI_SELECT_TABS: ReadonlySet<StudioTab> = new Set([
  'quick',
  'actuation',
  'switches',
  'lighting',
]);
const SINGLE_KEY_TABS: ReadonlySet<StudioTab> = new Set([
  'remap',
  'advanced',
  'gamepad',
]);
const KEY_SELECTABLE_TABS: ReadonlySet<StudioTab> = new Set([
  'quick',
  'actuation',
  'switches',
  'lighting',
  'remap',
  'gamepad',
]);
const FLASHED_CUSTOM_VERSION_KEY = 'leiifa60.flashedCustomVersion';

function loadFlashedCustomVersion(): string | null {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return null;
    const raw = window.localStorage.getItem(FLASHED_CUSTOM_VERSION_KEY);
    return raw && raw.trim() ? raw.trim() : null;
  } catch {
    return null;
  }
}

function switchTypeIdToTravelMm(swId: number): number {
  switch (swId) {
    case 3:
    case 7:
    case 9:
      return 3.4;
    case 4:
    case 6:
    case 8:
      return 3.5;
    case 5:
      return 4.0;
    case 10:
    case 11:
      return 3.3;
    default:
      return 3.5;
  }
}

function saveFlashedCustomVersion(tag: string | null): void {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return;
    if (!tag) {
      window.localStorage.removeItem(FLASHED_CUSTOM_VERSION_KEY);
    } else {
      const normalized = tag.startsWith('v') ? tag : `v${tag}`;
      window.localStorage.setItem(FLASHED_CUSTOM_VERSION_KEY, normalized);
    }
  } catch {
    // Ignore storage errors in restricted environments
  }
}

export interface TelemetryContextValue {
  analogSamples: readonly AnalogKeySample[];
  depthsMm: readonly number[];
}

export interface StudioContextValue {
  // Manifest
  manifest: FirmwareManifest;

  // Connection & Hardware State
  source: ConnectionSource;
  mode: DeviceMode;
  deviceName: string;
  connecting: boolean;
  connectionError: string | null;
  isPolling: boolean;

  // Draft-First Custom State
  /** Committed hardware/demo snapshot. */
  liveStatus: LibhmkStatus | null;
  /** Working draft snapshot — all studio editors read from `draft`. */
  draft: LibhmkStatus | null;
  /** Alias for `draft` (backward compatible). */
  customStatus: LibhmkStatus | null;
  diff: DraftDiffResult;
  isDirty: boolean;
  dirtyKeys: ReadonlySet<number>;
  dirtyTabs: ReadonlySet<StudioDirtyTab>;
  canUndo: boolean;
  canRedo: boolean;
  mutateDraft: (
    mutator: (draft: LibhmkStatus) => void,
    label?: string,
    options?: { mergeIntoLast?: boolean },
  ) => void;
  undo: () => void;
  redo: () => void;
  revert: () => void;
  reviewModalOpen: boolean;
  setReviewModalOpen: (v: boolean) => void;
  savingDraft: boolean;
  saveProgress: ApplyDiffProgress | null;
  saveDraftToKeyboard: () => Promise<ApplyDiffResult | null>;

  // Profile & Custom Hardware Commands
  switchProfile: (profileIndex: number) => Promise<void>;
  duplicateProfile: (dst: number, src: number) => Promise<void>;
  resetProfile: (profileIndex: number) => Promise<void>;
  rebootKeyboard: () => Promise<void>;

  // Live Board Health Telemetry (0xEE, v2.11+)
  healthBusy: boolean;
  refreshBoardHealth: () => Promise<void>;

  // Guided Calibration (0xE8 / 0xE9)
  calibration: CalibrationSession | null;
  startCalibration: (targetKeys?: readonly number[]) => Promise<void>;
  finishCalibration: () => Promise<void>;
  cancelCalibration: () => Promise<void>;

  // 4-Profile Custom JSON Backup & Restore
  exportCustomBackup: (
    onProgress?: (msg: string) => void,
  ) => Promise<LibhmkBackup | null>;
  loadCustomBackupIntoDraft: (
    backup: LibhmkBackup,
    applyLocalPrefs?: boolean,
  ) => void;
  restoreCustomBackupToKeyboard: (
    backup: LibhmkBackup,
    applyLocalPrefs?: boolean,
    onProgress?: (msg: string) => void,
  ) => Promise<boolean>;

  // Multi-Key Selection
  selectedKeys: ReadonlySet<number>;
  selectedKeyIndex: number;
  handleKeyClick: (keyIndex: number, modifiers?: KeyClickModifiers) => void;
  setKeySelected: (keyIndex: number, selected: boolean) => void;
  setSelectedKeyIndex: (idx: number) => void;
  setSelectedKeys: (keys: Iterable<number>) => void;
  selectAllKeys: () => void;
  selectWasdKeys: () => void;
  clearKeySelection: () => void;

  // Browser-Local Preferences (`localStorage`)
  localPrefs: StudioLocalPrefs;
  updateProfileMeta: (
    profileIndex: number,
    patch: { nickname?: string; icon?: string },
  ) => void;
  setKeyTravelMm: (
    keyIndices: readonly number[],
    travelMm: SwitchTravelMm,
    switchTypeId?: number,
  ) => void;
  getTravelMm: (keyIndex: number) => number;
  boardFinish: BoardFinishId;
  setBoardFinish: (finish: BoardFinishId) => void;
  accentHex: string;
  setAccentHex: (hex: string) => void;
  resetAccent: () => void;

  // UI Navigation & Shell Chrome
  activeTab: StudioTab;
  setActiveTab: (tab: StudioTab) => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: (v: boolean) => void;
  udevModalOpen: boolean;
  setUdevModalOpen: (v: boolean) => void;

  // Toasts
  toasts: readonly ToastItem[];
  addToast: (tone: 'ok' | 'warn' | 'bad', title: string, detail?: string) => void;
  dismissToast: (id: number) => void;

  // Firmware Hub Session State
  stockBackupSaved: boolean;
  stockBackupTimestamp: string | null;
  verifiedStockBin: VerifiedLocalBin | null;
  setVerifiedStockBin: (bin: VerifiedLocalBin | null) => void;
  flashInProgress: boolean;
  setFlashInProgress: (busy: boolean) => void;

  // Connection Actions
  connectWebHid: (modeFilter?: ConnectableMode) => Promise<ConnectableMode | null>;
  disconnect: () => Promise<void>;

  // Demo Mode Actions
  enterDemoMode: (initialMode?: ConnectableMode) => void;
  switchDemoMode: (nextMode: ConnectableMode) => void;
  demoKeyPressStart: (keyIdx: number) => void;
  demoKeyPressEnd: (keyIdx: number) => void;

  // Firmware & Stock Operations
  fetchBundledCustomFirmware: () => Promise<{
    bytes: Uint8Array;
    verifyResult: IapVerifyResult;
  }>;
  downloadStockBackup: (
    onProgress?: (p: StockProgress) => void,
  ) => Promise<StockBackupJson | null>;
  rebootCurrentDeviceToBootloader: () => Promise<void>;
  executeIapFlash: (
    bytes: Uint8Array,
    verifyOptions: VerifyFirmwareOptions,
    onProgress: (p: IapFlashProgress) => void,
  ) => Promise<IapFlashResult>;
  runStockImport: (
    json: string | StockBackupJson,
    sections: readonly StockImportSectionId[],
    onProgress?: (p: StockProgress) => void,
  ) => Promise<StockImportResult>;
  runStockFactoryReset: () => Promise<void>;
}

const StudioContext = createContext<StudioContextValue | null>(null);
const TelemetryContext = createContext<TelemetryContextValue | null>(null);

function triggerJsonDownload(filename: string, data: unknown): void {
  const blob = new Blob([JSON.stringify(data, null, 2)], {
    type: 'application/json',
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function isEditableTarget(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  const tag = el.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  return el.isContentEditable;
}

function hasOpenOverlay(): boolean {
  return Boolean(
    document.querySelector(
      '[role="dialog"], [role="listbox"], [role="tooltip"]:not(.sr-only)',
    ),
  );
}

export function StudioProvider({ children }: { children: ReactNode }) {
  const [manifest, setManifest] = useState<FirmwareManifest>(FALLBACK_MANIFEST);
  const [source, setSource] = useState<ConnectionSource>('disconnected');
  const [mode, setMode] = useState<DeviceMode>('disconnected');
  const [deviceName, setDeviceName] = useState<string>('MAD60 HE V2');
  const [connecting, setConnecting] = useState(false);
  const [connectionError, setConnectionError] = useState<string | null>(null);

  const [draftState, setDraftState] = useState<DraftState | null>(null);
  const [reviewModalOpen, setReviewModalOpen] = useState(false);
  const [savingDraft, setSavingDraft] = useState(false);
  const [saveProgress, setSaveProgress] = useState<ApplyDiffProgress | null>(null);

  const [analogSamples, setAnalogSamples] = useState<readonly AnalogKeySample[]>([]);
  const [depthsMm, setDepthsMm] = useState<readonly number[]>(ZERO_DEPTHS);
  const [isPolling, setIsPolling] = useState(false);

  const [localPrefs, setLocalPrefs] = useState<StudioLocalPrefs>(() => loadLocalPrefs());

  const [activeTab, setActiveTabState] = useState<StudioTab>('quick');
  const [selectedKeys, setSelectedKeysState] = useState<Set<number>>(
    () => new Set<number>(),
  );
  const [selectedKeyIndex, setSelectedKeyIndexState] = useState<number>(0);
  const selectionAnchorRef = useRef<number>(0);
  const selectedKeyIndexRef = useRef<number>(0);
  const selectedKeysRef = useRef<Set<number>>(selectedKeys);

  const [calibration, setCalibration] = useState<CalibrationSession | null>(null);
  const [healthBusy, setHealthBusy] = useState(false);

  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [udevModalOpen, setUdevModalOpen] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const [stockBackupSaved, setStockBackupSaved] = useState(false);
  const [stockBackupTimestamp, setStockBackupTimestamp] = useState<string | null>(null);
  const [verifiedStockBin, setVerifiedStockBin] = useState<VerifiedLocalBin | null>(null);
  const [flashInProgress, setFlashInProgress] = useState(false);

  // Refs for imperative hardware handles (always fresh, never stale in async flows)
  const transportRef = useRef<WebHidTransport | null>(null);
  const queueRef = useRef<HidCommandQueue | null>(null);
  const libhmkRef = useRef<LibhmkClient | null>(null);
  const hidDeviceRef = useRef<HIDDevice | null>(null);
  const demoRef = useRef<DemoController | null>(null);
  const demoUnsubsRef = useRef<Array<() => void>>([]);
  const toastIdRef = useRef(1);
  const flashInProgressRef = useRef(false);
  const savingDraftRef = useRef(false);
  const connectGenRef = useRef(0);
  const healthBusyRef = useRef(false);
  const prevDistancesRef = useRef<Uint8Array | null>(null);
  const prevQuantDepthsRef = useRef<Int16Array | null>(null);
  const modeRef = useRef<DeviceMode>('disconnected');
  const sourceRef = useRef<ConnectionSource>('disconnected');
  const localPrefsRef = useRef<StudioLocalPrefs>(localPrefs);
  const calibrationRef = useRef<CalibrationSession | null>(calibration);
  const draftStateRef = useRef<DraftState | null>(draftState);
  const activeTabRef = useRef<StudioTab>(activeTab);
  const reviewModalOpenRef = useRef<boolean>(reviewModalOpen);
  const udevModalOpenRef = useRef<boolean>(udevModalOpen);

  useEffect(() => {
    activeTabRef.current = activeTab;
  }, [activeTab]);

  useEffect(() => {
    selectedKeyIndexRef.current = selectedKeyIndex;
  }, [selectedKeyIndex]);

  useEffect(() => {
    selectedKeysRef.current = selectedKeys;
  }, [selectedKeys]);

  useEffect(() => {
    reviewModalOpenRef.current = reviewModalOpen;
  }, [reviewModalOpen]);

  useEffect(() => {
    udevModalOpenRef.current = udevModalOpen;
  }, [udevModalOpen]);

  useEffect(() => {
    flashInProgressRef.current = flashInProgress;
  }, [flashInProgress]);

  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);

  useEffect(() => {
    sourceRef.current = source;
  }, [source]);

  useEffect(() => {
    localPrefsRef.current = localPrefs;
  }, [localPrefs]);

  useEffect(() => {
    calibrationRef.current = calibration;
  }, [calibration]);

  useEffect(() => {
    draftStateRef.current = draftState;
  }, [draftState]);

  const accentHex = localPrefs.accentHex.toUpperCase();
  const boardFinish: BoardFinishId = localPrefs.boardFinish;

  // Apply persisted accent on mount & changes
  useEffect(() => {
    applyAccentCssVars(accentHex);
  }, [accentHex]);

  // Fetch pinned firmware manifest on mount
  useEffect(() => {
    let cancelled = false;
    fetch('/firmware/manifest.json')
      .then((res) => (res.ok ? res.json() : null))
      .then((data: FirmwareManifest | null) => {
        if (!cancelled && data && data.custom?.sha256) {
          setManifest({
            ...data,
            stock: {
              ...FALLBACK_MANIFEST.stock,
              ...data.stock,
              expectedSha256:
                data.stock?.expectedSha256 ?? FALLBACK_MANIFEST.stock.expectedSha256,
            },
          });
        }
      })
      .catch(() => {
        // Fallback manifest is already loaded
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const addToast = useCallback(
    (tone: 'ok' | 'warn' | 'bad', title: string, detail?: string) => {
      const id = toastIdRef.current++;
      setToasts((prev) => [...prev.slice(-3), { id, tone, title, detail }]);
      // F14: Keep critical error ('bad') toasts visible until the user dismisses them
      if (tone !== 'bad') {
        window.setTimeout(() => {
          setToasts((prev) => prev.filter((t) => t.id !== id));
        }, 5500);
      }
    },
    [],
  );

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  // ---------------- Local Prefs ----------------

  const setBoardFinish = useCallback((next: BoardFinishId) => {
    setLocalPrefs((prev) => updateLocalPrefs(prev, { boardFinish: next }));
  }, []);

  const setAccentHex = useCallback((hex: string) => {
    const normalized = saveAccent(hex);
    setLocalPrefs((prev) => updateLocalPrefs(prev, { accentHex: normalized }));
  }, []);

  const resetAccent = useCallback(() => {
    const normalized = saveAccent(COLORS.defaultAccent);
    setLocalPrefs((prev) => updateLocalPrefs(prev, { accentHex: normalized }));
  }, []);

  const updateProfileMeta = useCallback(
    (profileIndex: number, patch: { nickname?: string; icon?: string }) => {
      setLocalPrefs((prev) => setProfileMeta(prev, profileIndex, patch));
    },
    [],
  );

  const syncSwitchPrefsFromHardware = useCallback(
    (hwSwitchTypes: readonly number[] | null | undefined) => {
      if (!hwSwitchTypes || hwSwitchTypes.length !== KEY_COUNT) return;
      const switchTypeIds = hwSwitchTypes.map(sanitizeSwitchType);
      const switchTravelMm = switchTypeIds.map(switchTypeIdToTravelMm);
      const cur = localPrefsRef.current;
      const unchanged =
        cur.switchTypeIds.length === KEY_COUNT &&
        cur.switchTravelMm.length === KEY_COUNT &&
        switchTypeIds.every((id, i) => cur.switchTypeIds[i] === id) &&
        switchTravelMm.every((mm, i) => cur.switchTravelMm[i] === mm);
      if (unchanged) return;
      const nextPrefs = updateLocalPrefs(cur, {
        switchTypeIds,
        switchTravelMm,
      });
      localPrefsRef.current = nextPrefs;
      setLocalPrefs(nextPrefs);
    },
    [],
  );

  const setKeyTravelMm = useCallback(
    (
      keyIndices: readonly number[],
      travelMm: SwitchTravelMm,
      switchTypeId?: number,
    ) => {
      if (keyIndices.length === 0) return;
      const prevPrefs = localPrefsRef.current;
      const prevLiveSwitchTypes = draftStateRef.current?.live.switchTypes
        ? [...draftStateRef.current.live.switchTypes]
        : null;
      const prevDraftSwitchTypes = draftStateRef.current?.draft.switchTypes
        ? [...draftStateRef.current.draft.switchTypes]
        : null;

      const nextPrefs = setKeysTravelMm(
        prevPrefs,
        keyIndices,
        travelMm,
        switchTypeId,
      );
      localPrefsRef.current = nextPrefs;
      setLocalPrefs(nextPrefs);

      const nextTypes = nextPrefs.switchTypeIds.map(sanitizeSwitchType);
      const hwTarget =
        sourceRef.current === 'demo'
          ? demoRef.current
          : sourceRef.current === 'webhid' &&
              draftStateRef.current?.live.switchTypes !== null
            ? libhmkRef.current
            : null;

      if (hwTarget) {
        setDraftState((prev) =>
          prev
            ? {
                ...prev,
                live: { ...prev.live, switchTypes: [...nextTypes] },
                draft: { ...prev.draft, switchTypes: [...nextTypes] },
              }
            : prev,
        );
        void hwTarget
          .withExclusiveLock(() => hwTarget.setSwitchTypes(nextTypes))
          .catch((err) => {
            // Roll back optimistic localPrefs & draft switchTypes on hardware write error
            localPrefsRef.current = prevPrefs;
            saveLocalPrefs(prevPrefs);
            setLocalPrefs(prevPrefs);
            setDraftState((prev) =>
              prev
                ? {
                    ...prev,
                    live: {
                      ...prev.live,
                      switchTypes: prevLiveSwitchTypes ? [...prevLiveSwitchTypes] : null,
                    },
                    draft: {
                      ...prev.draft,
                      switchTypes: prevDraftSwitchTypes ? [...prevDraftSwitchTypes] : null,
                    },
                  }
                : prev,
            );
            const msg = err instanceof Error ? err.message : String(err);
            addToast('bad', 'Could not save switch types to keyboard', msg);
          });
      }
    },
    [addToast],
  );

  const getTravelMm = useCallback(
    (keyIndex: number) => getKeyTravelMm(localPrefs, keyIndex),
    [localPrefs],
  );

  // ---------------- Draft-First Engine ----------------

  const liveStatus = draftState?.live ?? null;
  const draft = draftState?.draft ?? null;

  const diff = useMemo<DraftDiffResult>(() => {
    if (!draftState) return EMPTY_DIFF;
    try {
      return computeDraftDiff(draftState.live, draftState.draft, {
        travelMmByKey: localPrefs.switchTravelMm,
      });
    } catch {
      return EMPTY_DIFF;
    }
  }, [draftState, localPrefs.switchTravelMm]);

  // F5: Warn before closing/reloading when unsaved draft edits or a firmware flash are active
  useEffect(() => {
    if (!diff.isDirty && !flashInProgress) return;
    const handleBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = '';
    };
    window.addEventListener('beforeunload', handleBeforeUnload);
    return () => window.removeEventListener('beforeunload', handleBeforeUnload);
  }, [diff.isDirty, flashInProgress]);

  const canUndo = draftState ? canUndoDraft(draftState) : false;
  const canRedo = draftState ? canRedoDraft(draftState) : false;

  const mutateDraft = useCallback(
    (
      mutator: (draft: LibhmkStatus) => void,
      label?: string,
      options?: { mergeIntoLast?: boolean },
    ) => {
      if (savingDraftRef.current) return;
      setDraftState((prev) => {
        if (!prev) return prev;
        return updateDraft(prev, mutator, label, options);
      });
    },
    [],
  );

  const undo = useCallback(() => {
    if (savingDraftRef.current) return;
    setDraftState((prev) => (prev ? undoDraft(prev) : prev));
  }, []);

  const redo = useCallback(() => {
    if (savingDraftRef.current) return;
    setDraftState((prev) => (prev ? redoDraft(prev) : prev));
  }, []);

  const revert = useCallback(() => {
    if (savingDraftRef.current) return;
    setDraftState((prev) => (prev ? revertDraft(prev) : prev));
    addToast('ok', 'Draft reverted', 'All unsaved edits discarded.');
  }, [addToast]);

  const saveDraftToKeyboard = useCallback(async (): Promise<ApplyDiffResult | null> => {
    if (savingDraftRef.current) return null;
    const st = draftStateRef.current;
    if (!st) return null;
    const target =
      sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
    if (!target) {
      addToast('bad', 'Save failed', 'No LeiifaMLv2 device is connected.');
      return null;
    }

    savingDraftRef.current = true;
    setSavingDraft(true);
    setSaveProgress(null);
    try {
      const res = await applyDiff(target, st.live, st.draft, (p) => {
        setSaveProgress(p);
      });
      setDraftState((prev) => (prev ? commitDraft(prev, res.updatedLive) : prev));
      setReviewModalOpen(false);
      addToast(
        'ok',
        'Saved changes to keyboard',
        `Applied ${res.appliedOps} ranged write operation${res.appliedOps === 1 ? '' : 's'} cleanly.`,
      );
      return res;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      // Re-read live hardware state into draftState.live while keeping user's draft intact
      try {
        const freshLive =
          sourceRef.current === 'demo' && demoRef.current
            ? demoRef.current.getStatus()
            : libhmkRef.current
              ? await libhmkRef.current.readStatus({
                  flashedReleaseHint: loadFlashedCustomVersion(),
                })
              : null;
        if (freshLive) {
          setDraftState((prev) =>
            prev ? { ...prev, live: cloneLibhmkStatus(freshLive) } : prev,
          );
        }
      } catch {
        // Ignore follow-up read error if device disconnected
      }
      addToast('bad', 'Save to keyboard failed', msg);
      return null;
    } finally {
      savingDraftRef.current = false;
      setSavingDraft(false);
      setSaveProgress(null);
    }
  }, [addToast]);

  // ---------------- Multi-Select Keys ----------------

  const commitSelectedKeyIndex = useCallback((idx: number) => {
    selectedKeyIndexRef.current = idx;
    setSelectedKeyIndexState(idx);
  }, []);

  const setSelectedKeyIndex = useCallback(
    (idx: number) => {
      if (idx < 0 || idx >= KEY_COUNT) return;
      selectionAnchorRef.current = idx;
      commitSelectedKeyIndex(idx);
      setSelectedKeysState(new Set([idx]));
    },
    [commitSelectedKeyIndex],
  );

  const setSelectedKeys = useCallback(
    (keys: Iterable<number>) => {
      const next = new Set<number>();
      let last = -1;
      for (const k of keys) {
        if (k >= 0 && k < KEY_COUNT) {
          next.add(k);
          last = k;
        }
      }
      setSelectedKeysState(next);
      if (last >= 0) {
        commitSelectedKeyIndex(last);
        selectionAnchorRef.current = last;
      }
    },
    [commitSelectedKeyIndex],
  );

  const setKeySelected = useCallback(
    (keyIndex: number, selected: boolean) => {
      if (keyIndex < 0 || keyIndex >= KEY_COUNT) return;
      setSelectedKeysState((prev) => {
        const has = prev.has(keyIndex);
        if (has === selected) return prev;
        const next = new Set(prev);
        if (selected) next.add(keyIndex);
        else next.delete(keyIndex);
        return next;
      });
      if (selected) {
        commitSelectedKeyIndex(keyIndex);
        selectionAnchorRef.current = keyIndex;
      }
    },
    [commitSelectedKeyIndex],
  );

  const handleKeyClick = useCallback(
    (keyIndex: number, modifiers?: KeyClickModifiers) => {
      if (keyIndex < 0 || keyIndex >= KEY_COUNT) return;
      const shift = Boolean(modifiers?.shiftKey);
      const isMultiTab = MULTI_SELECT_TABS.has(activeTabRef.current);
      const toggle = isMultiTab || Boolean(modifiers?.ctrlKey || modifiers?.metaKey);

      if (shift) {
        const anchor = selectionAnchorRef.current;
        const lo = Math.min(anchor, keyIndex);
        const hi = Math.max(anchor, keyIndex);
        setSelectedKeysState((prev) => {
          const next = toggle ? new Set(prev) : new Set<number>();
          for (let i = lo; i <= hi; i++) next.add(i);
          return next;
        });
        commitSelectedKeyIndex(keyIndex);
        return;
      }

      if (toggle) {
        setSelectedKeysState((prev) => {
          const next = new Set(prev);
          if (next.has(keyIndex)) {
            next.delete(keyIndex);
          } else {
            next.add(keyIndex);
          }
          return next;
        });
        commitSelectedKeyIndex(keyIndex);
        selectionAnchorRef.current = keyIndex;
        return;
      }

      selectionAnchorRef.current = keyIndex;
      commitSelectedKeyIndex(keyIndex);
      setSelectedKeysState(new Set([keyIndex]));
    },
    [commitSelectedKeyIndex],
  );

  const selectAllKeys = useCallback(() => {
    const all = new Set<number>();
    for (let i = 0; i < KEY_COUNT; i++) all.add(i);
    setSelectedKeysState(all);
  }, []);

  const selectWasdKeys = useCallback(() => {
    setSelectedKeysState(new Set(WASD_INDICES));
    commitSelectedKeyIndex(16);
    selectionAnchorRef.current = 16;
  }, [commitSelectedKeyIndex]);

  const clearKeySelection = useCallback(() => {
    setSelectedKeysState(new Set());
  }, []);

  // F19: Collapse multi-key selections when switching from a multi-select tab into a single-key workflow tab
  const setActiveTab = useCallback((tab: StudioTab) => {
    const prevTab = activeTabRef.current;
    if (MULTI_SELECT_TABS.has(prevTab) && SINGLE_KEY_TABS.has(tab)) {
      setSelectedKeysState((prev) => {
        if (prev.size <= 1) return prev;
        const primary = selectedKeyIndexRef.current;
        return primary >= 0 && primary < KEY_COUNT ? new Set([primary]) : new Set();
      });
    }
    activeTabRef.current = tab;
    setActiveTabState(tab);
  }, []);

  // Global keyboard shortcuts (Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z / Ctrl+S / Ctrl+A / Esc)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (calibrationRef.current?.active) return;
      if (isEditableTarget(e.target) || isEditableTarget(document.activeElement)) return;

      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();

      if (mod && key === 'z') {
        if (modeRef.current !== 'custom' || savingDraftRef.current) return;
        e.preventDefault();
        if (e.shiftKey) {
          redo();
        } else {
          undo();
        }
        return;
      }

      if (mod && key === 'y') {
        if (modeRef.current !== 'custom' || savingDraftRef.current) return;
        e.preventDefault();
        redo();
        return;
      }

      if (mod && key === 's') {
        if (modeRef.current !== 'custom' || savingDraftRef.current) return;
        e.preventDefault();
        const st = draftStateRef.current;
        if (st) {
          try {
            const d = computeDraftDiff(st.live, st.draft, {
              travelMmByKey: localPrefsRef.current.switchTravelMm,
            });
            if (d.isDirty) setReviewModalOpen(true);
          } catch {
            // Ignore malformed draft diff on shortcut
          }
        }
        return;
      }

      // F7: Ctrl+A / Cmd+A selects all keys on key-selectable tabs when no modal/overlay is open
      if (mod && !e.altKey && key === 'a') {
        if (modeRef.current !== 'custom') return;
        if (reviewModalOpenRef.current || udevModalOpenRef.current || hasOpenOverlay()) {
          return;
        }
        if (!KEY_SELECTABLE_TABS.has(activeTabRef.current)) return;
        e.preventDefault();
        selectAllKeys();
        return;
      }

      // F7: Escape clears key selection when no modal, overlay, or popover/dropdown handled it
      if (e.key === 'Escape' && !e.defaultPrevented) {
        if (modeRef.current !== 'custom') return;
        if (reviewModalOpenRef.current || udevModalOpenRef.current || hasOpenOverlay()) {
          return;
        }
        if (selectedKeysRef.current.size > 0) {
          clearKeySelection();
        }
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [clearKeySelection, redo, selectAllKeys, undo]);

  // ---------------- Telemetry Processing (+ Calibration Progress Tracking) ----------------

  const handleDepthFrame = useCallback((samples: readonly AnalogKeySample[]) => {
    const prefs = localPrefsRef.current;
    const n = samples.length;
    const prevDist = prevDistancesRef.current;
    const prevQuant = prevQuantDepthsRef.current;
    const scaled = new Array<number>(n);
    const nextDist = new Uint8Array(n);
    const nextQuant = new Int16Array(n);
    let changed = !prevDist || !prevQuant || prevDist.length !== n || prevQuant.length !== n;

    for (let i = 0; i < n; i++) {
      const s = samples[i];
      const travel = getKeyTravelMm(prefs, s.keyIndex);
      const mm =
        s.distanceUm !== undefined ? s.distanceUm / 1000 : distToMmFor(s.distance, travel);
      const q = Math.round(mm * 100);
      scaled[i] = mm;
      nextDist[i] = s.distance;
      nextQuant[i] = q;
      if (!changed && (prevDist![i] !== s.distance || prevQuant![i] !== q)) {
        changed = true;
      }
    }

    if (changed) {
      prevDistancesRef.current = nextDist;
      prevQuantDepthsRef.current = nextQuant;
      setAnalogSamples(samples);
      setDepthsMm(scaled);
    }

    // Track keys pressed past 90%/92% bottom-out during guided calibration
    const cal = calibrationRef.current;
    if (cal?.active) {
      let added = false;
      const nextPressed = new Set(cal.pressed);
      for (const idx of cal.targets) {
        if (!nextPressed.has(idx)) {
          const sample = samples[idx];
          const travel = getKeyTravelMm(prefs, idx);
          const reached = sample
            ? sample.distanceUm !== undefined
              ? sample.distanceUm / 1000 >= travel * 0.9
              : sample.distance >= 235
            : false;
          if (reached) {
            nextPressed.add(idx);
            added = true;
          }
        }
      }
      if (added) {
        setCalibration({ ...cal, pressed: nextPressed });
      }
    }
  }, []);

  // ---------------- Hardware Lifecycle ----------------

  const teardownHardware = useCallback(async () => {
    if (libhmkRef.current) {
      libhmkRef.current.stopDepthPolling();
      libhmkRef.current = null;
    }
    setIsPolling(false);
    healthBusyRef.current = false;
    setHealthBusy(false);
    queueRef.current = null;
    if (transportRef.current) {
      try {
        await transportRef.current.close();
      } catch {
        // ignore close errors on detached devices
      }
      transportRef.current = null;
    }
    hidDeviceRef.current = null;
  }, []);

  const teardownDemo = useCallback(() => {
    for (const unsub of demoUnsubsRef.current) unsub();
    demoUnsubsRef.current = [];
    if (demoRef.current) {
      demoRef.current.dispose();
      demoRef.current = null;
    }
    setIsPolling(false);
  }, []);

  const refreshBoardHealthInternal = useCallback(
    async (opts?: { silent?: boolean }) => {
      if (healthBusyRef.current) return;
      const target =
        sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
      if (!target) return;

      healthBusyRef.current = true;
      setHealthBusy(true);
      try {
        const result = await target.measureHealth(200);
        if (!result) return;
        setDraftState((prev) =>
          prev
            ? {
                ...prev,
                live: {
                  ...prev.live,
                  health: result.health,
                  measuredScanHz: result.scanHz,
                },
                draft: {
                  ...prev.draft,
                  health: result.health,
                  measuredScanHz: result.scanHz,
                },
              }
            : prev,
        );
      } catch (err) {
        if (!opts?.silent) {
          const msg = err instanceof Error ? err.message : String(err);
          addToast('bad', 'Board health read failed', msg);
        }
      } finally {
        healthBusyRef.current = false;
        setHealthBusy(false);
      }
    },
    [addToast],
  );

  const refreshBoardHealth = useCallback(
    () => refreshBoardHealthInternal({ silent: false }),
    [refreshBoardHealthInternal],
  );

  const attachWebHidDevice = useCallback(
    async (device: HIDDevice, detectedMode: ConnectableMode) => {
      const gen = ++connectGenRef.current;
      await teardownHardware();
      teardownDemo();
      if (gen !== connectGenRef.current) return;

      const packetSize =
        detectedMode === 'stock'
          ? STOCK_PACKET_SIZE
          : detectedMode === 'bootloader'
          ? IAP_PACKET_SIZE
          : LIBHMK_PACKET_SIZE;

      const transport = new WebHidTransport(device, packetSize);
      await transport.open();
      if (gen !== connectGenRef.current) {
        try {
          await transport.close();
        } catch {
          // ignore close error on superseded attach
        }
        return;
      }
      const queue = new HidCommandQueue(transport);

      hidDeviceRef.current = device;
      transportRef.current = transport;
      queueRef.current = queue;
      sourceRef.current = 'webhid';
      modeRef.current = detectedMode;

      prevDistancesRef.current = null;
      prevQuantDepthsRef.current = null;
      setSource('webhid');
      setMode(detectedMode);
      setDeviceName(device.productName || 'MAD60 HE V2');
      setConnectionError(null);
      setDepthsMm(ZERO_DEPTHS);
      setAnalogSamples([]);
      setCalibration(null);

      if (detectedMode === 'custom') {
        const client = new LibhmkClient(queue);
        libhmkRef.current = client;
        try {
          const st = await client.readStatus({
            flashedReleaseHint: loadFlashedCustomVersion(),
          });
          if (gen !== connectGenRef.current) {
            client.stopDepthPolling();
            return;
          }
          syncSwitchPrefsFromHardware(st.switchTypes);
          setDraftState(createDraft(st));
          setActiveTabState((prev) => {
            const next = prev === 'firmware' ? 'firmware' : 'quick';
            activeTabRef.current = next;
            return next;
          });
          client.startDepthPolling(handleDepthFrame, {
            intervalMs: 16,
            travelMm: 4.0,
            onError: () => {
              // Transient polling timeout ignored while queue is busy
            },
          });
          setIsPolling(true);
          if (st.health) {
            void refreshBoardHealthInternal({ silent: true });
          }
          addToast(
            'ok',
            `Connected in Custom ${st.versionString}`,
            `Live 60 Hz telemetry & full Draft Studio active (${st.options.highPollingRateEnabled ? '8 kHz' : '1 kHz'} USB).`,
          );
        } catch (err) {
          if (gen !== connectGenRef.current) return;
          const msg = err instanceof Error ? err.message : String(err);
          await teardownHardware();
          if (gen !== connectGenRef.current) return;
          sourceRef.current = 'disconnected';
          modeRef.current = 'disconnected';
          prevDistancesRef.current = null;
          prevQuantDepthsRef.current = null;
          setSource('disconnected');
          setMode('disconnected');
          setDraftState(null);
          setDepthsMm(ZERO_DEPTHS);
          setAnalogSamples([]);
          setConnectionError(
            `Could not read keyboard status (${msg}). Ensure leiifa60-he.exe or hub.f.gg is closed.`,
          );
          addToast(
            'bad',
            'Custom HID read failed',
            `${msg}. Ensure leiifa60-he.exe or hub.f.gg is closed.`,
          );
        }
      } else if (detectedMode === 'stock') {
        setDraftState(null);
        setActiveTab('firmware');
        addToast(
          'ok',
          'Connected in Stock HE 1.01 mode',
          'Opened Firmware Hub for backup, verification, and LeiifaMLv2 v2.14 upgrade.',
        );
      } else if (detectedMode === 'bootloader') {
        setDraftState(null);
        setActiveTab('firmware');
        addToast(
          'warn',
          'Bootloader Recovery Mode (373B:210D)',
          'Ready to flash verified LeiifaMLv2 v2.14 or user-supplied Stock HE 1.01.',
        );
      }
    },
    [
      addToast,
      handleDepthFrame,
      refreshBoardHealthInternal,
      setActiveTab,
      syncSwitchPrefsFromHardware,
      teardownDemo,
      teardownHardware,
    ],
  );

  // Watch WebHID disconnect events
  useEffect(() => {
    if (!isWebHidSupported()) return;
    return subscribeHidEvents({
      onDisconnect: (detected) => {
        if (hidDeviceRef.current && detected.device === hidDeviceRef.current) {
          if (flashInProgressRef.current) return;
          void teardownHardware().then(() => {
            connectGenRef.current += 1;
            sourceRef.current = 'disconnected';
            modeRef.current = 'disconnected';
            prevDistancesRef.current = null;
            prevQuantDepthsRef.current = null;
            setSource('disconnected');
            setMode('disconnected');
            setDraftState(null);
            setCalibration(null);
            setDepthsMm(ZERO_DEPTHS);
            setAnalogSamples([]);
            addToast('warn', 'Keyboard disconnected', 'USB-C connection closed.');
          });
        }
      },
    });
  }, [addToast, teardownHardware]);

  // Cleanup on unmount
  useEffect(() => {
    return () => {
      connectGenRef.current += 1;
      void teardownHardware();
      teardownDemo();
    };
  }, [teardownDemo, teardownHardware]);

  const connectWebHid = useCallback(
    async (modeFilter?: ConnectableMode): Promise<ConnectableMode | null> => {
      if (!isWebHidSupported()) {
        setConnectionError(
          'WebHID is not supported in this browser. Use Chromium (Chrome, Edge, Brave) or Preview Demo Mode.',
        );
        return null;
      }
      setConnecting(true);
      setConnectionError(null);
      try {
        const picked = await requestKeyboardDevice(modeFilter);
        if (!picked) {
          // User explicitly cancelled the browser WebHID picker — NEVER auto-fallback
          return null;
        }
        if (
          picked.mode !== 'custom' &&
          picked.mode !== 'stock' &&
          picked.mode !== 'bootloader'
        ) {
          return null;
        }
        await attachWebHidDevice(picked.device, picked.mode);
        return picked.mode;
      } catch (err) {
        if (err instanceof BlockedV1DeviceError) {
          setMode('blocked_v1');
          setConnectionError(err.message);
          addToast('bad', 'MAD60 HE V1 Blocked', err.message);
        } else {
          const msg = err instanceof Error ? err.message : String(err);
          setConnectionError(msg);
          addToast('bad', 'WebHID connection failed', msg);
        }
        return null;
      } finally {
        setConnecting(false);
      }
    },
    [addToast, attachWebHidDevice],
  );

  const disconnect = useCallback(async () => {
    connectGenRef.current += 1;
    await teardownHardware();
    teardownDemo();
    sourceRef.current = 'disconnected';
    modeRef.current = 'disconnected';
    prevDistancesRef.current = null;
    prevQuantDepthsRef.current = null;
    setSource('disconnected');
    setMode('disconnected');
    setDraftState(null);
    setCalibration(null);
    setDepthsMm(ZERO_DEPTHS);
    setAnalogSamples([]);
    setConnectionError(null);
    setActiveTab('quick');
  }, [setActiveTab, teardownDemo, teardownHardware]);

  const refreshCustomStatus = useCallback(async () => {
    if (sourceRef.current === 'demo' && demoRef.current) {
      setDraftState(createDraft(demoRef.current.getStatus()));
      return;
    }
    const client = libhmkRef.current;
    if (!client) return;
    try {
      const prevScanHz = draftStateRef.current?.live.measuredScanHz ?? null;
      const st = await client.readStatus({
        flashedReleaseHint: loadFlashedCustomVersion(),
      });
      if (st.health && st.measuredScanHz == null && prevScanHz != null) {
        st.measuredScanHz = prevScanHz;
      }
      syncSwitchPrefsFromHardware(st.switchTypes);
      setDraftState(createDraft(st));
      if (st.health) {
        void refreshBoardHealthInternal({ silent: true });
      }
      addToast('ok', 'Status refreshed', `Custom ${st.versionString} read cleanly.`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addToast('bad', 'Refresh failed', msg);
    }
  }, [addToast, refreshBoardHealthInternal, syncSwitchPrefsFromHardware]);

  // ---------------- Custom Profile & Hardware Commands ----------------

  const switchProfile = useCallback(
    async (profileIndex: number) => {
      const target =
        sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
      if (!target) return;
      try {
        const prevScanHz = draftStateRef.current?.live.measuredScanHz ?? null;
        await target.setProfile(profileIndex);
        const fresh =
          sourceRef.current === 'demo'
            ? demoRef.current!.getStatus()
            : await libhmkRef.current!.readStatus({
                flashedReleaseHint: loadFlashedCustomVersion(),
              });
        if (fresh.health && fresh.measuredScanHz == null && prevScanHz != null) {
          fresh.measuredScanHz = prevScanHz;
        }
        setDraftState(createDraft(fresh));
        addToast(
          'ok',
          `Switched to Profile P${profileIndex + 1}`,
          localPrefsRef.current.profileNicknames[profileIndex] || undefined,
        );
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        addToast('bad', 'Profile switch failed', msg);
      }
    },
    [addToast],
  );

  const duplicateProfile = useCallback(
    async (dst: number, src: number) => {
      const target =
        sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
      if (!target) return;
      try {
        await target.duplicateProfile(dst, src);
        addToast('ok', `Copied P${src + 1} → P${dst + 1}`);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        addToast('bad', 'Duplicate profile failed', msg);
      }
    },
    [addToast],
  );

  const resetProfile = useCallback(
    async (profileIndex: number) => {
      const target =
        sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
      if (!target) return;
      try {
        const prevScanHz = draftStateRef.current?.live.measuredScanHz ?? null;
        await target.resetProfile(profileIndex);
        const fresh =
          sourceRef.current === 'demo'
            ? demoRef.current!.getStatus()
            : await libhmkRef.current!.readStatus({
                flashedReleaseHint: loadFlashedCustomVersion(),
              });
        if (fresh.health && fresh.measuredScanHz == null && prevScanHz != null) {
          fresh.measuredScanHz = prevScanHz;
        }
        setDraftState(createDraft(fresh));
        addToast('ok', `Reset Profile P${profileIndex + 1} to defaults`);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        addToast('bad', 'Reset profile failed', msg);
      }
    },
    [addToast],
  );

  const rebootKeyboard = useCallback(async () => {
    if (sourceRef.current === 'demo') {
      addToast('ok', 'Keyboard rebooted (Demo)', 'Polling rate applied.');
      return;
    }
    const client = libhmkRef.current;
    if (!client) return;
    try {
      await client.reboot();
      await teardownHardware();
      sourceRef.current = 'disconnected';
      modeRef.current = 'disconnected';
      setSource('disconnected');
      setMode('disconnected');
      setDraftState(null);
      addToast(
        'ok',
        'Keyboard rebooting',
        'Reconnect via WebHID once USB-C re-enumerates (~2 seconds).',
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addToast('bad', 'Reboot failed', msg);
    }
  }, [addToast, teardownHardware]);

  // ---------------- Guided Key Calibration (0xE8 / 0xE9) ----------------

  const startCalibration = useCallback(
    async (targetKeys?: readonly number[]) => {
      const targets =
        targetKeys && targetKeys.length > 0
          ? Array.from(new Set(targetKeys)).filter((k) => k >= 0 && k < KEY_COUNT)
          : Array.from({ length: KEY_COUNT }, (_, i) => i);

      const target =
        sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
      if (!target) {
        addToast('bad', 'Calibration unavailable', 'Connect in LeiifaMLv2 mode first.');
        return;
      }

      try {
        if (targets.length >= KEY_COUNT) {
          await target.recalibrate();
        } else {
          await target.resetKeyCalibration(targets);
        }
        setCalibration({
          active: true,
          targets,
          pressed: new Set<number>(),
          startedAt: Date.now(),
        });
        addToast(
          'ok',
          'Calibration started',
          `Press each of the ${targets.length} highlighted key${targets.length === 1 ? '' : 's'} firmly to bottom-out, then click Finish & Save.`,
        );
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        addToast('bad', 'Failed to start calibration', msg);
      }
    },
    [addToast],
  );

  const finishCalibration = useCallback(async () => {
    const target =
      sourceRef.current === 'demo' ? demoRef.current : libhmkRef.current;
    if (!target) return;
    try {
      await target.saveCalibrationThreshold();
      setCalibration(null);
      const fresh =
        sourceRef.current === 'demo'
          ? demoRef.current!.getStatus()
          : await libhmkRef.current!.readStatus({
              flashedReleaseHint: loadFlashedCustomVersion(),
            });
      setDraftState((prev) =>
        prev
          ? {
              ...prev,
              live: { ...prev.live, keyCal: fresh.keyCal },
              draft: { ...prev.draft, keyCal: fresh.keyCal },
            }
          : createDraft(fresh),
      );
      addToast(
        'ok',
        'Calibration saved to flash',
        'Updated Hall rest & bottom-out spans persisted.',
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addToast('bad', 'Save calibration failed', msg);
    }
  }, [addToast]);

  const cancelCalibration = useCallback(async () => {
    setCalibration(null);
    await refreshCustomStatus();
    addToast('warn', 'Calibration exited', 'Reloaded saved calibration spans.');
  }, [addToast, refreshCustomStatus]);

  // ---------------- 4-Profile Custom JSON Backup & Restore ----------------

  const exportCustomBackup = useCallback(
    async (onProgress?: (msg: string) => void): Promise<LibhmkBackup | null> => {
      try {
        let backup: LibhmkBackup;
        if (sourceRef.current === 'demo' && demoRef.current) {
          onProgress?.('Packaging all 4 onboard profiles + local preferences…');
          backup = demoRef.current.readFullBackup(localPrefsRef.current);
        } else if (libhmkRef.current) {
          backup = await readFullBackup(libhmkRef.current, {
            localPrefs: localPrefsRef.current,
            onProgress: (msg) => onProgress?.(msg),
          });
        } else {
          throw new Error('Connect in LeiifaMLv2 mode to export a 4-profile backup.');
        }

        const dateTag = new Date().toISOString().slice(0, 10);
        triggerJsonDownload(`leiifa60-custom-backup-${dateTag}.json`, backup);
        addToast(
          'ok',
          'Exported 4-Profile JSON Backup',
          'Includes all 4 onboard profiles, global options, nicknames, and per-key switch travel.',
        );
        return backup;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        addToast('bad', 'Backup export failed', msg);
        return null;
      }
    },
    [addToast],
  );

  const loadCustomBackupIntoDraft = useCallback(
    (backup: LibhmkBackup, applyPrefs = true) => {
      if (savingDraftRef.current) return;
      const currentDraft = draftStateRef.current;
      if (!currentDraft) {
        addToast('warn', 'No active LeiifaMLv2 session', 'Connect in LeiifaMLv2 mode first.');
        return;
      }

      const activeProf = currentDraft.draft.profile;
      const targetProfIdx =
        activeProf < backup.profiles.length ? activeProf : backup.active_profile;
      const restored = backupProfileToStatus(
        backup,
        targetProfIdx,
        cloneLibhmkStatus(currentDraft.draft),
      );
      // Keep the currently selected profile index so diff applies cleanly to current slot
      restored.profile = activeProf;

      // Sanitize any SP_BOOT (0xD4) entries where live hardware doesn't already have SP_BOOT
      let strippedSpBootCount = 0;
      for (let l = 0; l < restored.keymaps.length; l++) {
        const liveLayer = currentDraft.live.keymaps[l];
        const nextLayer = restored.keymaps[l];
        for (let k = 0; k < nextLayer.length; k++) {
          if (nextLayer[k] === LIBHMK_KC_SP_BOOT && liveLayer?.[k] !== LIBHMK_KC_SP_BOOT) {
            nextLayer[k] = liveLayer?.[k] ?? 0x00;
            strippedSpBootCount += 1;
          }
        }
      }

      setDraftState((prev) =>
        prev
          ? updateDraft(
              prev,
              (d) => {
                d.options = restored.options;
                d.keymaps = restored.keymaps;
                d.actuation = restored.actuation;
                if (d.actuationHd !== undefined && restored.actuationHd !== undefined) {
                  d.actuationHd = restored.actuationHd;
                }
                d.advancedKeys = restored.advancedKeys;
                d.macros = restored.macros;
                d.gamepadButtons = restored.gamepadButtons;
                d.gamepadOptions = restored.gamepadOptions;
                d.rgb = restored.rgb;
                d.rgbLayers = restored.rgbLayers;
                d.rgbPerKey = restored.rgbPerKey;
                d.indicators = restored.indicators;
                if (d.perfConfig !== null && restored.perfConfig) {
                  d.perfConfig = {
                    antiTouch: restored.perfConfig.antiTouch,
                    hyperTachyon: restored.perfConfig.hyperTachyon,
                    tournamentSafe: Boolean(restored.perfConfig.tournamentSafe),
                    priorityKeys: [...restored.perfConfig.priorityKeys],
                  };
                }
              },
              'Load JSON backup into draft',
            )
          : prev,
      );

      if (applyPrefs) {
        if (backup.local_prefs) {
          const normalized = normalizeLocalPrefs(backup.local_prefs);
          saveLocalPrefs(normalized);
          localPrefsRef.current = normalized;
          setLocalPrefs(normalized);
          saveAccent(normalized.accentHex);
        } else if (
          Array.isArray(backup.switch_types) &&
          backup.switch_types.length >= KEY_COUNT
        ) {
          const switchTypeIds = backup.switch_types
            .slice(0, KEY_COUNT)
            .map((id) => (Number.isFinite(id) ? id : 4));
          const switchTravelMm = switchTypeIds.map(switchTypeIdToTravelMm);
          const nextPrefs = updateLocalPrefs(localPrefsRef.current, {
            switchTravelMm,
            switchTypeIds,
          });
          localPrefsRef.current = nextPrefs;
          setLocalPrefs(nextPrefs);
        }
      }

      if (strippedSpBootCount > 0) {
        addToast(
          'warn',
          'Protected bootloader key preserved',
          `Skipped ${strippedSpBootCount} SP_BOOT (0xD4) keymap binding${strippedSpBootCount === 1 ? '' : 's'} that did not match live hardware.`,
        );
      }

      addToast(
        'ok',
        'Active profile loaded into Draft',
        'Review changes in the Change Review Modal before saving to keyboard.',
      );
      setReviewModalOpen(true);
    },
    [addToast],
  );

  const restoreCustomBackupToKeyboard = useCallback(
    async (
      backup: LibhmkBackup,
      applyPrefs = true,
      onProgress?: (msg: string) => void,
    ): Promise<boolean> => {
      if (savingDraftRef.current) return false;
      const isDemo = sourceRef.current === 'demo' && demoRef.current !== null;
      const client = libhmkRef.current;
      if (!isDemo && !client) {
        addToast('warn', 'No active LeiifaMLv2 session', 'Connect in LeiifaMLv2 mode first.');
        return false;
      }

      savingDraftRef.current = true;
      setSavingDraft(true);
      try {
        let fresh: LibhmkStatus;
        if (isDemo) {
          onProgress?.('Restoring all 4 onboard profiles (Demo)…');
          demoRef.current!.restoreFullBackup(backup);
          fresh = demoRef.current!.getStatus();
        } else {
          await restoreFullBackup(client!, backup, (p) => {
            onProgress?.(p.message);
          });
          onProgress?.('Refreshing keyboard state…');
          const prevScanHz = draftStateRef.current?.live.measuredScanHz ?? null;
          fresh = await client!.readStatus({
            flashedReleaseHint: loadFlashedCustomVersion(),
          });
          if (fresh.health && fresh.measuredScanHz == null && prevScanHz != null) {
            fresh.measuredScanHz = prevScanHz;
          }
        }

        setDraftState(createDraft(fresh));

        if (applyPrefs && backup.local_prefs) {
          const normalized = normalizeLocalPrefs(backup.local_prefs);
          saveLocalPrefs(normalized);
          localPrefsRef.current = normalized;
          setLocalPrefs(normalized);
          saveAccent(normalized.accentHex);
        } else if (
          applyPrefs &&
          Array.isArray(backup.switch_types) &&
          backup.switch_types.length >= KEY_COUNT &&
          !fresh.switchTypes
        ) {
          const switchTypeIds = backup.switch_types.slice(0, KEY_COUNT).map(sanitizeSwitchType);
          const switchTravelMm = switchTypeIds.map(switchTypeIdToTravelMm);
          const nextPrefs = updateLocalPrefs(localPrefsRef.current, {
            switchTravelMm,
            switchTypeIds,
          });
          localPrefsRef.current = nextPrefs;
          setLocalPrefs(nextPrefs);
        }

        // Always keep browser switch travel synced with onboard v2.10+ switch_types if present
        if (fresh.switchTypes) {
          syncSwitchPrefsFromHardware(fresh.switchTypes);
        }

        setReviewModalOpen(false);
        addToast(
          'ok',
          'Restored all 4 profiles to keyboard',
          `All 4 onboard profiles, global options, RGB${fresh.switchTypes ? ', and onboard switch types' : ''} synced cleanly.`,
        );
        return true;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        // Re-sync live status if partial write happened
        try {
          if (libhmkRef.current && sourceRef.current === 'webhid') {
            const liveFresh = await libhmkRef.current.readStatus({
              flashedReleaseHint: loadFlashedCustomVersion(),
            });
            setDraftState(createDraft(liveFresh));
          }
        } catch {
          // Ignore follow-up read error
        }
        addToast('bad', 'Full 4-profile restore failed', msg);
        return false;
      } finally {
        savingDraftRef.current = false;
        setSavingDraft(false);
      }
    },
    [addToast, syncSwitchPrefsFromHardware],
  );

  // ---------------- Demo Mode ----------------

  const enterDemoMode = useCallback(
    (initialMode: ConnectableMode = 'custom') => {
      connectGenRef.current += 1;
      void teardownHardware();
      teardownDemo();

      const ctrl = new DemoController(initialMode);
      demoRef.current = ctrl;
      prevDistancesRef.current = null;
      prevQuantDepthsRef.current = null;

      const unsubState = ctrl.subscribeState((st) => {
        modeRef.current = st.mode;
        setMode(st.mode);
        setDeviceName(st.productName);
        if (st.mode === 'custom') {
          setDraftState((prev) => {
            if (!prev || prev.live.profile !== st.customStatus.profile) {
              return createDraft(st.customStatus);
            }
            // Sync read-only telemetry (keyCal / health / measuredScanHz) without clobbering user draft edits
            const calChanged =
              JSON.stringify(prev.live.keyCal) !== JSON.stringify(st.customStatus.keyCal);
            const healthChanged =
              prev.live.health?.frameSeq !== st.customStatus.health?.frameSeq ||
              prev.live.measuredScanHz !== st.customStatus.measuredScanHz;
            if (!calChanged && !healthChanged) return prev;
            const nextKeyCal = st.customStatus.keyCal
              ? st.customStatus.keyCal.map((c) => ({ ...c }))
              : null;
            const nextHealth = st.customStatus.health
              ? {
                  ...st.customStatus.health,
                  ...(st.customStatus.health.ext
                    ? { ext: { ...st.customStatus.health.ext } }
                    : {}),
                }
              : null;
            const nextScanHz = st.customStatus.measuredScanHz ?? null;
            return {
              ...prev,
              live: {
                ...prev.live,
                keyCal: nextKeyCal,
                health: nextHealth,
                measuredScanHz: nextScanHz,
              },
              draft: {
                ...prev.draft,
                keyCal: nextKeyCal ? nextKeyCal.map((c) => ({ ...c })) : null,
                health: nextHealth
                  ? {
                      ...nextHealth,
                      ...(nextHealth.ext ? { ext: { ...nextHealth.ext } } : {}),
                    }
                  : null,
                measuredScanHz: nextScanHz,
              },
            };
          });
        } else {
          setDraftState(null);
        }
      });
      const unsubDepth = ctrl.subscribeDepth(handleDepthFrame);
      demoUnsubsRef.current = [unsubState, unsubDepth];

      ctrl.start({ attachKeyboard: true, intervalMs: 16 });
      sourceRef.current = 'demo';
      modeRef.current = initialMode;
      setSource('demo');
      setCalibration(null);
      setIsPolling(initialMode === 'custom');
      setConnectionError(null);
      setActiveTab(initialMode === 'custom' ? 'quick' : 'firmware');
    },
    [handleDepthFrame, setActiveTab, teardownDemo, teardownHardware],
  );

  const switchDemoMode = useCallback(
    (nextMode: ConnectableMode) => {
      const ctrl = demoRef.current;
      if (!ctrl) return;
      prevDistancesRef.current = null;
      prevQuantDepthsRef.current = null;
      ctrl.switchMode(nextMode);
      modeRef.current = nextMode;
      setIsPolling(nextMode === 'custom');
      setCalibration(null);
      if (nextMode === 'custom') {
        setDraftState(createDraft(ctrl.getStatus()));
      } else {
        setDraftState(null);
      }
      setActiveTab(nextMode === 'custom' ? 'quick' : 'firmware');
    },
    [setActiveTab],
  );

  const demoKeyPressStart = useCallback((keyIdx: number) => {
    demoRef.current?.setKeyPressed(keyIdx, true);
  }, []);

  const demoKeyPressEnd = useCallback((keyIdx: number) => {
    demoRef.current?.setKeyPressed(keyIdx, false);
  }, []);

  // ---------------- Firmware & Stock Operations ----------------

  const fetchBundledCustomFirmware = useCallback(async () => {
    const res = await fetch(manifest.custom.file);
    if (!res.ok) {
      throw new Error(
        `Failed to fetch bundled firmware (${manifest.custom.file}): HTTP ${res.status}`,
      );
    }
    const buf = await res.arrayBuffer();
    const bytes = new Uint8Array(buf);
    const verifyResult = await verifyFirmwareImage(bytes, {
      expectedKind: 'custom',
      expectedSha256: manifest.custom.sha256,
    });
    if (!verifyResult.ok) {
      throw new Error(
        `Bundled firmware failed verification: ${verifyResult.errors.join('; ')}`,
      );
    }
    return { bytes, verifyResult };
  }, [manifest]);

  const downloadStockBackup = useCallback(
    async (
      onProgress?: (p: StockProgress) => void,
    ): Promise<StockBackupJson | null> => {
      try {
        let backup: StockBackupJson;
        if (sourceRef.current === 'demo') {
          onProgress?.({
            step: 'Reading Stock HE 1.01 settings (Demo)…',
            current: 1,
            total: 2,
            percent: 50,
          });
          await new Promise((r) => setTimeout(r, 350));
          backup = createDemoStockBackup() as unknown as StockBackupJson;
          onProgress?.({
            step: 'Backup ready',
            current: 2,
            total: 2,
            percent: 100,
          });
        } else {
          if (
            !queueRef.current ||
            modeRef.current !== 'stock' ||
            transportRef.current?.productId !== STOCK_PID
          ) {
            throw new Error(
              'Keyboard must be connected in Stock HE 1.01 mode (373B:1122).',
            );
          }
          backup = await dumpStockBackup(queueRef.current, onProgress);
        }

        triggerJsonDownload('stock-default.json', backup);
        setStockBackupSaved(true);
        setStockBackupTimestamp(new Date().toLocaleTimeString());
        addToast(
          'ok',
          'Saved stock-default.json',
          'Keep this file safe. You can drop it into the Import Dropbox after returning to Stock.',
        );
        return backup;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        addToast('bad', 'Stock backup failed', msg);
        return null;
      }
    },
    [addToast],
  );

  const rebootCurrentDeviceToBootloader = useCallback(async () => {
    if (sourceRef.current === 'demo') {
      await new Promise((r) => setTimeout(r, 400));
      demoRef.current?.switchMode('bootloader');
      modeRef.current = 'bootloader';
      setIsPolling(false);
      return;
    }

    if (modeRef.current === 'stock') {
      if (!queueRef.current) throw new Error('Stock HID queue not connected.');
      await rebootStockToBootloader(queueRef.current);
      await teardownHardware();
      modeRef.current = 'disconnected';
      return;
    }

    if (modeRef.current === 'custom') {
      if (!libhmkRef.current) throw new Error('LeiifaMLv2 device not connected.');
      libhmkRef.current.stopDepthPolling();
      setIsPolling(false);
      await libhmkRef.current.rebootToBootloader();
      await teardownHardware();
      modeRef.current = 'disconnected';
      return;
    }

    if (modeRef.current === 'bootloader') {
      return;
    }

    throw new Error('No keyboard connected to reboot into bootloader.');
  }, [teardownHardware]);

  const executeIapFlash = useCallback(
    async (
      bytes: Uint8Array,
      verifyOptions: VerifyFirmwareOptions,
      onProgress: (p: IapFlashProgress) => void,
    ): Promise<IapFlashResult> => {
      if (sourceRef.current === 'demo') {
        const verifyResult = await verifyFirmwareImage(bytes, verifyOptions);
        if (!verifyResult.ok) {
          throw new Error(verifyResult.errors.join('; '));
        }
        const totalChunks = Math.ceil(verifyResult.info.payloadSize / 54);
        onProgress({
          stage: 'verify',
          currentChunk: 0,
          totalChunks,
          percent: 5,
          message: `Verified ${verifyResult.kind} image (${verifyResult.info.pageCount} pages, SHA-256 ${verifyResult.info.sha256.slice(0, 12)}…)`,
        });
        await new Promise((r) => setTimeout(r, 320));
        onProgress({
          stage: 'settle',
          currentChunk: 0,
          totalChunks,
          percent: 12,
          message: 'Waiting 1200 ms bootloader settle window (Demo)…',
        });
        await new Promise((r) => setTimeout(r, 400));
        onProgress({
          stage: 'erase',
          currentChunk: 0,
          totalChunks,
          percent: 22,
          message: `Erasing ${verifyResult.info.pageCount} flash pages (${verifyResult.info.pageCount * 20} ms)…`,
        });
        await new Promise((r) => setTimeout(r, 450));
        const steps = 12;
        for (let i = 1; i <= steps; i++) {
          const chunk = Math.min(totalChunks, Math.round((i / steps) * totalChunks));
          onProgress({
            stage: 'write',
            currentChunk: chunk,
            totalChunks,
            percent: 22 + Math.round((i / steps) * 70),
            message: `Streaming 54B AA 03 chunks (${chunk}/${totalChunks}) · OR-check ACK verified`,
          });
          await new Promise((r) => setTimeout(r, 110));
        }
        onProgress({
          stage: 'reboot',
          currentChunk: totalChunks,
          totalChunks,
          percent: 96,
          message: 'Sending AA 96 Finish & Reboot…',
        });
        await new Promise((r) => setTimeout(r, 350));
        onProgress({
          stage: 'done',
          currentChunk: totalChunks,
          totalChunks,
          percent: 100,
          message: 'Flash complete! Keyboard rebooted cleanly.',
        });
        return {
          ok: true,
          verifyResult,
          pagesFlashed: verifyResult.info.pageCount,
          chunksWritten: totalChunks,
          rebootDisconnected: true,
          batteryStatus: {
            ok: true,
            status: 'unknown',
            level: null,
            charging: null,
            message: 'Demo Mode power check OK',
          },
        };
      }

      if (
        !queueRef.current ||
        modeRef.current !== 'bootloader' ||
        transportRef.current?.productId !== BOOT_PID
      ) {
        throw new Error(
          'Keyboard must be connected in DuckBread Bootloader mode (373B:210D) before flashing.',
        );
      }

      const result = await flashFirmwareIap(queueRef.current, bytes, {
        verifyOptions,
        onProgress,
      });
      if (result.verifyResult.kind === 'custom') {
        const isPinned =
          result.verifyResult.info.sha256.toUpperCase() ===
          manifest.custom.sha256.toUpperCase();
        saveFlashedCustomVersion(
          isPinned ? manifest.custom.version : result.verifyResult.info.versionTag,
        );
      } else {
        saveFlashedCustomVersion(null);
      }
      await teardownHardware();
      modeRef.current = 'disconnected';
      return result;
    },
    [manifest.custom.sha256, manifest.custom.version, teardownHardware],
  );

  const runStockImport = useCallback(
    async (
      json: string | StockBackupJson,
      sections: readonly StockImportSectionId[],
      onProgress?: (p: StockProgress) => void,
    ): Promise<StockImportResult> => {
      if (sourceRef.current === 'demo') {
        const total = Math.max(1, sections.length);
        for (let i = 0; i < sections.length; i++) {
          onProgress?.({
            step: `Applying ${sections[i]} (Demo)…`,
            current: i + 1,
            total,
            percent: Math.round(((i + 1) / total) * 100),
          });
          await new Promise((r) => setTimeout(r, 200));
        }
        const verifiedSections = sections.filter((s) =>
          ['actuation', 'rapidTrigger', 'deadzone', 'switchTypes', 'backlight'].includes(
            s,
          ),
        );
        return {
          ok: true,
          appliedSections: [...sections],
          skippedSections: [],
          verifiedSections,
          warnings: [
            'Demo Mode simulation: hardware-verified sections checked with read-back; slot (2,12) preserved and switch types 10/11 blocked.',
          ],
          errors: [],
          blockedSwitchKeys: [],
        };
      }

      if (
        !queueRef.current ||
        modeRef.current !== 'stock' ||
        transportRef.current?.productId !== STOCK_PID
      ) {
        throw new Error(
          'Keyboard must be connected in Stock HE 1.01 mode (373B:1122).',
        );
      }

      return importStockBackup(queueRef.current, json, sections, onProgress);
    },
    [],
  );

  const runStockFactoryReset = useCallback(async () => {
    if (sourceRef.current === 'demo') {
      await new Promise((r) => setTimeout(r, 450));
      addToast(
        'ok',
        'Factory Reset sent (Demo)',
        'Sent 96 96 96 97 EEPROM/EasyFlash wipe + reboot simulation.',
      );
      return;
    }

    if (
      !queueRef.current ||
      modeRef.current !== 'stock' ||
      transportRef.current?.productId !== STOCK_PID
    ) {
      throw new Error(
        'Keyboard must be connected in Stock HE 1.01 mode (373B:1122).',
      );
    }

    await resetStockToFactory(queueRef.current);
    await teardownHardware();
    sourceRef.current = 'disconnected';
    modeRef.current = 'disconnected';
    setSource('disconnected');
    setMode('disconnected');
    addToast(
      'ok',
      'Stock Factory Reset triggered',
      'Sent 96 96 96 97 wipe + reboot. Reconnect via WebHID once the keyboard finishes rebooting.',
    );
  }, [addToast, teardownHardware]);

  const telemetryValue = useMemo<TelemetryContextValue>(
    () => ({
      analogSamples,
      depthsMm,
    }),
    [analogSamples, depthsMm],
  );

  const value = useMemo<StudioContextValue>(
    () => ({
      manifest,
      source,
      mode,
      deviceName,
      connecting,
      connectionError,
      isPolling,

      liveStatus,
      draft,
      customStatus: draft,
      diff,
      isDirty: diff.isDirty,
      dirtyKeys: diff.dirtyKeys,
      dirtyTabs: diff.dirtyTabs,
      canUndo,
      canRedo,
      mutateDraft,
      undo,
      redo,
      revert,
      reviewModalOpen,
      setReviewModalOpen,
      savingDraft,
      saveProgress,
      saveDraftToKeyboard,

      switchProfile,
      duplicateProfile,
      resetProfile,
      rebootKeyboard,

      healthBusy,
      refreshBoardHealth,

      calibration,
      startCalibration,
      finishCalibration,
      cancelCalibration,

      exportCustomBackup,
      loadCustomBackupIntoDraft,
      restoreCustomBackupToKeyboard,

      selectedKeys,
      selectedKeyIndex,
      handleKeyClick,
      setKeySelected,
      setSelectedKeyIndex,
      setSelectedKeys,
      selectAllKeys,
      selectWasdKeys,
      clearKeySelection,

      localPrefs,
      updateProfileMeta,
      setKeyTravelMm,
      getTravelMm,
      boardFinish,
      setBoardFinish,
      accentHex,
      setAccentHex,
      resetAccent,

      activeTab,
      setActiveTab,
      sidebarCollapsed,
      setSidebarCollapsed,
      udevModalOpen,
      setUdevModalOpen,

      toasts,
      addToast,
      dismissToast,

      stockBackupSaved,
      stockBackupTimestamp,
      verifiedStockBin,
      setVerifiedStockBin,
      flashInProgress,
      setFlashInProgress,

      connectWebHid,
      disconnect,

      enterDemoMode,
      switchDemoMode,
      demoKeyPressStart,
      demoKeyPressEnd,

      fetchBundledCustomFirmware,
      downloadStockBackup,
      rebootCurrentDeviceToBootloader,
      executeIapFlash,
      runStockImport,
      runStockFactoryReset,
    }),
    [
      manifest,
      source,
      mode,
      deviceName,
      connecting,
      connectionError,
      isPolling,
      liveStatus,
      draft,
      diff,
      canUndo,
      canRedo,
      mutateDraft,
      undo,
      redo,
      revert,
      reviewModalOpen,
      savingDraft,
      saveProgress,
      saveDraftToKeyboard,
      switchProfile,
      duplicateProfile,
      resetProfile,
      rebootKeyboard,
      healthBusy,
      refreshBoardHealth,
      calibration,
      startCalibration,
      finishCalibration,
      cancelCalibration,
      exportCustomBackup,
      loadCustomBackupIntoDraft,
      restoreCustomBackupToKeyboard,
      selectedKeys,
      selectedKeyIndex,
      handleKeyClick,
      setKeySelected,
      setSelectedKeyIndex,
      setSelectedKeys,
      selectAllKeys,
      selectWasdKeys,
      clearKeySelection,
      localPrefs,
      updateProfileMeta,
      setKeyTravelMm,
      getTravelMm,
      boardFinish,
      setBoardFinish,
      accentHex,
      setAccentHex,
      resetAccent,
      activeTab,
      setActiveTab,
      sidebarCollapsed,
      udevModalOpen,
      toasts,
      addToast,
      dismissToast,
      stockBackupSaved,
      stockBackupTimestamp,
      verifiedStockBin,
      flashInProgress,
      connectWebHid,
      disconnect,
      enterDemoMode,
      switchDemoMode,
      demoKeyPressStart,
      demoKeyPressEnd,
      fetchBundledCustomFirmware,
      downloadStockBackup,
      rebootCurrentDeviceToBootloader,
      executeIapFlash,
      runStockImport,
      runStockFactoryReset,
    ],
  );

  return (
    <StudioContext.Provider value={value}>
      <TelemetryContext.Provider value={telemetryValue}>
        {children}
      </TelemetryContext.Provider>
    </StudioContext.Provider>
  );
}

export function useStudio(): StudioContextValue {
  const ctx = useContext(StudioContext);
  if (!ctx) {
    throw new Error('useStudio must be used inside <StudioProvider>');
  }
  return ctx;
}

export function useTelemetry(): TelemetryContextValue {
  const ctx = useContext(TelemetryContext);
  if (!ctx) {
    throw new Error('useTelemetry must be used inside <StudioProvider>');
  }
  return ctx;
}
