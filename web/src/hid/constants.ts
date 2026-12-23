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
} as const;

/** Alias for `LIBHMK_CMD.GET_HEALTH` (`0xEE`, LeiifaMLv2 v2.11+ live board health telemetry). */
export const CMD_GET_HEALTH = LIBHMK_CMD.GET_HEALTH;

/** Aliases for `0xEF`/`0xF0` (LeiifaMLv2 v2.14+ Anti-Touch & Hyper-Tachyon priority config). */
export const CMD_GET_PERF_CONFIG = LIBHMK_CMD.GET_PERF_CONFIG;
export const CMD_SET_PERF_CONFIG = LIBHMK_CMD.SET_PERF_CONFIG;

/** Performance config flag bits (`0xEF`/`0xF0`, LeiifaMLv2 v2.14+). */
export const PERF_FLAGS = {
  ANTI_TOUCH: 1 << 0,
  HYPER_TACHYON: 1 << 1,
  MASK: 0x03,
} as const;

/** Maximum number of priority keys supported by the Hyper-Tachyon interleaved scanner. */
export const PERF_MAX_PRIORITY_KEYS = 8;

/** Wire payload length (bytes after opcode) for `GET_PERF_CONFIG` / `SET_PERF_CONFIG`. */
export const PERF_CONFIG_WIRE_LEN = 16;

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
