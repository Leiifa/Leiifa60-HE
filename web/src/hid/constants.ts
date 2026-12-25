/**
 * Hardware constants, WebHID endpoint descriptors, and protocol opcodes for the
 * MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7).
 *
 * All empirical constants match `src/iap.rs`, `src/device.rs`, `src/proto.rs`,
 * and `src/libhmk.rs` 100%.
 */

/** Shared MADLIONS / DuckBread USB Vendor ID. */
export const VID = 0x373b;
export const BOOT_VID = VID;

/** Stock HE 1.01 firmware (QMK/VIA + vendor 0x96 channel). */
export const STOCK_PID = 0x1122;
export const STOCK_USAGE_PAGE = 0xff60;
export const STOCK_USAGE = 0x0061;
export const STOCK_PACKET_SIZE = 32;

/** DuckBread factory IAP bootloader (32 KB at 0x08000000..0x08007FFF). */
export const BOOT_PID = 0x210d;
export const IAP_USAGE_PAGE = 0x00ff;
export const IAP_USAGE = 0x0001;
export const IAP_PACKET_SIZE = 64;

/** Custom libhmk firmware (8 kHz + Stage 4 Layered RGB). */
export const LIBHMK_PID = 0x1123;
export const LIBHMK_USAGE_PAGE = 0xffab;
export const LIBHMK_USAGE = 0x00ab;
export const LIBHMK_PACKET_SIZE = 64;

/**
 * Blocked MAD60 HE V1 product IDs (different MCU/hardware — NEVER flash V2
 * firmware or open V2 config commands against these PIDs).
 */
export const BLOCKED_V1_PID_MIN = 0x1053;
export const BLOCKED_V1_PID_MAX = 0x105d;
export const BLOCKED_V1_PIDS: readonly number[] = [
  0x1053, 0x1054, 0x1055, 0x1056, 0x1057, 0x1058, 0x1059, 0x105a, 0x105b, 0x105c, 0x105d,
];

/** Returns true if `pid` belongs to the incompatible MAD60 HE V1 hardware range (`0x1053..0x105D`). */
export function isBlockedV1Pid(pid: number): boolean {
  return Number.isInteger(pid) && pid >= BLOCKED_V1_PID_MIN && pid <= BLOCKED_V1_PID_MAX;
}

/** Official manufacturer CDN URL for Stock HE 1.01 firmware (MAD60 HE V2 Ultra). */
export const OFFICIAL_STOCK_CDN_URL =
  'https://cdn.atk.pro/device/download/keyboard/mad60/MAD60HEV2_%E6%97%97%E8%88%B0%E7%89%88_V101.bin';

/** Linux udev rule granting non-root WebHID access to all VID 373B interfaces. */
export const LINUX_UDEV_RULE =
  'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="373b", MODE="0666", TAG+="uaccess"';

export type ConnectableMode = 'stock' | 'custom' | 'bootloader';
export type DeviceMode = ConnectableMode | 'blocked_v1' | 'disconnected';

export interface HidEndpointSpec {
  readonly mode: ConnectableMode;
  readonly label: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly usagePage: number;
  readonly usage: number;
  readonly packetSize: number;
}

export const HID_ENDPOINTS: Record<ConnectableMode, HidEndpointSpec> = {
  stock: {
    mode: 'stock',
    label: 'Stock HE 1.01 (373B:1122)',
    vendorId: VID,
    productId: STOCK_PID,
    usagePage: STOCK_USAGE_PAGE,
    usage: STOCK_USAGE,
    packetSize: STOCK_PACKET_SIZE,
  },
  custom: {
    mode: 'custom',
    label: 'LeiifaMLv2 8 kHz (373B:1123)',
    vendorId: VID,
    productId: LIBHMK_PID,
    usagePage: LIBHMK_USAGE_PAGE,
    usage: LIBHMK_USAGE,
    packetSize: LIBHMK_PACKET_SIZE,
  },
  bootloader: {
    mode: 'bootloader',
    label: 'DuckBread IAP Bootloader (373B:210D)',
    vendorId: VID,
    productId: BOOT_PID,
    usagePage: IAP_USAGE_PAGE,
    usage: IAP_USAGE,
    packetSize: IAP_PACKET_SIZE,
  },
};

/** Exact WebHID filter for Stock HE 1.01 (VID:PID + UsagePage/Usage). */
export const STOCK_HID_FILTER: HIDDeviceFilter = {
  vendorId: VID,
  productId: STOCK_PID,
  usagePage: STOCK_USAGE_PAGE,
  usage: STOCK_USAGE,
};

/** Exact WebHID filter for Custom libhmk (VID:PID + UsagePage/Usage). */
export const CUSTOM_HID_FILTER: HIDDeviceFilter = {
  vendorId: VID,
  productId: LIBHMK_PID,
  usagePage: LIBHMK_USAGE_PAGE,
  usage: LIBHMK_USAGE,
};

/** Exact WebHID filter for DuckBread IAP Bootloader (VID:PID + UsagePage/Usage). */
export const BOOTLOADER_HID_FILTER: HIDDeviceFilter = {
  vendorId: VID,
  productId: BOOT_PID,
  usagePage: IAP_USAGE_PAGE,
  usage: IAP_USAGE,
};

/** All three valid MAD60 HE V2 WebHID filters (excludes blocked V1 PIDs). */
export const ALL_MAD60_HID_FILTERS: readonly HIDDeviceFilter[] = [
  CUSTOM_HID_FILTER,
  STOCK_HID_FILTER,
  BOOTLOADER_HID_FILTER,
];

/** Custom `libhmk` protocol limits matching `src/libhmk.rs`. */
export const LIBHMK_LIMITS = {
  NUM_PROFILES: 4,
  NUM_LAYERS: 4,
  NUM_KEYS: 61,
  NUM_ADVANCED_KEYS: 32,
  NUM_MACRO_NODES: 128,
  ADV_KEY_WIRE_LEN: 12,
  MACRO_NODE_WIRE_LEN: 4,
  MACRO_NODE_NONE: 0xff,
  RGB_LED_COUNT: 61,
  RGB_MAX_LAYERS: 4,
  RGB_SOFT_CAP: 178,
  RGB_INDICATORS_WIRE_LEN: 26,
  SWITCH_TYPE_DEFAULT: 4,
  SWITCH_TYPE_MIN: 3,
  SWITCH_TYPE_MAX: 9,
} as const;

/** Custom `libhmk` Raw HID command opcodes (`src/libhmk.rs`). */
export const LIBHMK_CMD = {
  FIRMWARE_VERSION: 0x00,
  REBOOT: 0x01,
  BOOTLOADER: 0x02,
  RECALIBRATE: 0x04,
  ANALOG_INFO: 0x05,
  GET_PROFILE: 0x08,
  GET_OPTIONS: 0x09,
  SET_OPTIONS: 0x0a,
  RESET_PROFILE: 0x0b,
  DUPLICATE_PROFILE: 0x0c,
  SAVE_CALIBRATION_THRESHOLD: 0x0f,
  UNKNOWN: 0xff,

  GET_KEYMAP: 0x80,
  SET_KEYMAP: 0x81,
  GET_ACTUATION_MAP: 0x82,
  SET_ACTUATION_MAP: 0x83,
  GET_ADVANCED_KEYS: 0x84,
  SET_ADVANCED_KEYS: 0x85,
  GET_GAMEPAD_BUTTONS: 0x88,
  SET_GAMEPAD_BUTTONS: 0x89,
  GET_GAMEPAD_OPTIONS: 0x8a,
  SET_GAMEPAD_OPTIONS: 0x8b,
  GET_MACROS: 0x8c,
  SET_MACROS: 0x8d,

  RGB_GET_STATE: 0xe0,
  RGB_SET_STATE: 0xe1,
  RGB_GET_LAYER: 0xe2,
  RGB_SET_LAYER: 0xe3,
  RGB_GET_PER_KEY: 0xe4,
  RGB_SET_PER_KEY: 0xe5,
  RGB_APPLY_PRESET: 0xe6,
  SET_PROFILE: 0xe7,
  RESET_KEY_CALIBRATION: 0xe8,
  GET_KEY_CALIBRATION: 0xe9,
  RGB_GET_INDICATORS: 0xea,
  RGB_SET_INDICATORS: 0xeb,
  GET_SWITCH_TYPES: 0xec,
  SET_SWITCH_TYPES: 0xed,
  GET_HEALTH: 0xee,
  GET_PERF_CONFIG: 0xef,
  SET_PERF_CONFIG: 0xf0,
  GET_ACTUATION_HD: 0xf1,
  SET_ACTUATION_HD: 0xf2,
  ANALOG_INFO_HD: 0xf3,
} as const;

/** Alias for `LIBHMK_CMD.GET_HEALTH` (`0xEE`, LeiifaMLv2 v2.11+ live board health telemetry). */
export const CMD_GET_HEALTH = LIBHMK_CMD.GET_HEALTH;

/** Aliases for `0xEF`/`0xF0` (LeiifaMLv2 v2.14+ Anti-Touch, Hyper-Tachyon & v2.15+ Tournament Safe). */
export const CMD_GET_PERF_CONFIG = LIBHMK_CMD.GET_PERF_CONFIG;
export const CMD_SET_PERF_CONFIG = LIBHMK_CMD.SET_PERF_CONFIG;

/** Aliases for `0xF1`/`0xF2`/`0xF3` (LeiifaMLv2 v2.15+ ACT2 0.005 mm high-res actuation & 1 um live travel). */
export const CMD_GET_ACTUATION_HD = LIBHMK_CMD.GET_ACTUATION_HD;
export const CMD_SET_ACTUATION_HD = LIBHMK_CMD.SET_ACTUATION_HD;
export const CMD_ANALOG_INFO_HD = LIBHMK_CMD.ANALOG_INFO_HD;

/** ACT2 high-resolution actuation & live telemetry constants (`loop2_dsp_spec.md` §4). */
export const ACT2_LIMITS = {
  /** Wire physical step size in micrometers (0.005 mm). */
  UNIT_UM: 5,
  /** Wire physical step size in millimeters. */
  UNIT_MM: 0.005,
  /** Maximum travel value in 0.005 mm units (4.000 mm). */
  MAX_UNITS: 800,
  /** Minimum actuation point in 0.005 mm units (0.010 mm). */
  MIN_ACT_UNITS: 2,
  /** Keys per `0xF1`/`0xF2` packet (4 bytes/key -> 60 B payload). */
  KEYS_PER_PACKET: 15,
  /** Keys per `0xF3` high-res analog packet (4 bytes/key -> 60 B payload). */
  ANALOG_HD_KEYS_PER_PACKET: 15,
} as const;

/** Performance config flag bits (`0xEF`/`0xF0`, LeiifaMLv2 v2.14+ / v2.15+). */
export const PERF_FLAGS = {
  ANTI_TOUCH: 1 << 0,
  HYPER_TACHYON: 1 << 1,
  TOURNAMENT_SAFE: 1 << 2,
  MASK: 0x07,
} as const;

/** Maximum number of priority keys supported by the Hyper-Tachyon interleaved scanner. */
export const PERF_MAX_PRIORITY_KEYS = 8;

/** Maximum number of distinct hardware mux channels for Tachyon 2.0 priority keys (v2.15+ cap). */
export const PERF_MAX_PRIORITY_MUXES = 4;

/** Wire payload length (bytes after opcode) for `GET_PERF_CONFIG` / `SET_PERF_CONFIG`. */
export const PERF_CONFIG_WIRE_LEN = 16;

/** Exact hardware mux-group mapping (0..7) for each of the 61 keys on MAD60 HE V2. */
export const KEY_TO_MUX: readonly number[] = [
  1, 2, 6, 2, 6, 2, 6, 1, 2, 6, 2, 6, 6, 7, 2, 1, 4, 1, 4, 1, 4, 2, 1, 4, 1, 4, 4, 6, 3, 0,
  5, 0, 5, 0, 5, 7, 0, 5, 0, 7, 5, 4, 7, 3, 7, 3, 7, 5, 3, 7, 3, 0, 3, 6, 7, 3, 3, 5, 3, 0,
  1,
];

/** Keys routed through ADC channel PA7 (28.5-cycle / 41-cycle total sample time on Loop 1/2). */
export const PA7_KEYS: readonly number[] = [13, 27, 40, 52, 59, 60];

/** Extended `0xEE` board health tail length in bytes (bytes 17..=40, LeiifaMLv2 v2.15+). */
export const HEALTH_EXT_WIRE_LEN = 24;

/** Extended `0xEE` `fw_feature_flags` bitfield (LeiifaMLv2 v2.15+). */
export const HEALTH_FEAT_FLAGS = {
  ACT2_HD: 1 << 0,
  SOF_PHASE_LOCK: 1 << 1,
  PVM_2V9_GUARD: 1 << 2,
  TOURNAMENT_SAFE_AVAIL: 1 << 3,
  MUX_BLEED_SHIELD: 1 << 4,
  WL_DEBOUNCE: 1 << 5,
  WL_RAM_FALLBACK: 1 << 6,
  MAGNETIC_ANOMALY: 1 << 7,
  SOF_LOCKED_NOW: 1 << 8,
  TOURNAMENT_ACTIVE: 1 << 9,
} as const;

/** RGB indicator flag bits (`src/libhmk.rs` v2.09+). */
export const RGB_IND_FLAGS = {
  CAPS_EN: 1 << 0,
  FN_EN: 1 << 1,
  FN_SMART_GROUPS: 1 << 2,
  FN_DIM_UNMAPPED: 1 << 3,
  SHOW_IN_TACHYON: 1 << 4,
  ACTIVE_PROFILE: 1 << 5,
  DEFAULT_FLAGS: 0x3f,
} as const;
