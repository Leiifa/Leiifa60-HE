/**
 * WebHID capability check, strict VID:PID + UsagePage/Usage device picker,
 * auto-reconnect scanner, and connect/disconnect lifecycle subscriptions.
 */

import {
  ALL_MAD60_HID_FILTERS,
  BOOT_PID,
  BOOTLOADER_HID_FILTER,
  CUSTOM_HID_FILTER,
  HID_ENDPOINTS,
  LIBHMK_PID,
  STOCK_HID_FILTER,
  STOCK_PID,
  VID,
  isBlockedV1Pid,
  type ConnectableMode,
  type DeviceMode,
} from './constants';

export interface DetectedDevice {
  readonly device: HIDDevice;
  readonly mode: DeviceMode;
  readonly packetSize: number;
  readonly productName: string;
  readonly vendorId: number;
  readonly productId: number;
}

export class BlockedV1DeviceError extends Error {
  readonly vendorId: number;
  readonly productId: number;

  constructor(vendorId: number, productId: number) {
    const vidHex = vendorId.toString(16).toUpperCase().padStart(4, '0');
    const pidHex = productId.toString(16).toUpperCase().padStart(4, '0');
    super(
      `Blocked MAD60 HE V1 device (${vidHex}:${pidHex}). MAD60 HE V1 uses incompatible hardware and is strictly blocked to prevent bricking.`,
    );
    this.name = 'BlockedV1DeviceError';
    this.vendorId = vendorId;
    this.productId = productId;
  }
}

/** Returns true when running in a Chromium-family browser with WebHID enabled. */
export function isWebHidSupported(): boolean {
  return (
    typeof navigator !== 'undefined' &&
    'hid' in navigator &&
    navigator.hid != null &&
    typeof navigator.hid.requestDevice === 'function' &&
    typeof navigator.hid.getDevices === 'function'
  );
}

/** Classifies a HIDDevice into one of the MAD60 HE V2 modes or `'blocked_v1'` / `'disconnected'`. */
export function classifyHidDevice(device: Pick<HIDDevice, 'vendorId' | 'productId'>): DeviceMode {
  if (device.vendorId !== VID) {
    return 'disconnected';
  }
  if (isBlockedV1Pid(device.productId)) {
    return 'blocked_v1';
  }
  if (device.productId === BOOT_PID) {
    return 'bootloader';
  }
  if (device.productId === LIBHMK_PID) {
    return 'custom';
  }
  if (device.productId === STOCK_PID) {
    return 'stock';
  }
  return 'disconnected';
}

/**
 * Verifies that the HIDDevice exposes the exact expected top-level collection
 * (`usagePage` + `usage`) so Chrome never opens the standard keyboard/mouse
 * interface instead of the vendor config/IAP/libhmk channel.
 */
export function hasExpectedUsageCollection(
  device: Pick<HIDDevice, 'collections'>,
  mode: ConnectableMode,
): boolean {
  const collections = device.collections;
  if (!collections || collections.length === 0) {
    // Allow synthetic mocks or platforms that omit collection metadata when PID already matched.
    return true;
  }
  const spec = HID_ENDPOINTS[mode];
  return collections.some(
    (col) => col.usagePage === spec.usagePage && col.usage === spec.usage,
  );
}

/**
 * Builds strict `HIDDeviceFilter[]` with BOTH `vendorId`/`productId` AND
 * `usagePage`/`usage` for the requested mode(s). Never includes blocked V1 PIDs.
 */
export function getFiltersForMode(
  modeFilter?: ConnectableMode | readonly ConnectableMode[],
): HIDDeviceFilter[] {
  if (!modeFilter) {
    return [...ALL_MAD60_HID_FILTERS];
  }
  const modes = Array.isArray(modeFilter) ? modeFilter : [modeFilter];
  const filters: HIDDeviceFilter[] = [];
  for (const mode of modes) {
    if (mode === 'custom') filters.push({ ...CUSTOM_HID_FILTER });
    else if (mode === 'stock') filters.push({ ...STOCK_HID_FILTER });
    else if (mode === 'bootloader') filters.push({ ...BOOTLOADER_HID_FILTER });
  }
  return filters;
}

function toDetectedDevice(device: HIDDevice): DetectedDevice | null {
  const mode = classifyHidDevice(device);
  if (mode === 'disconnected') {
    return null;
  }
  if (mode === 'blocked_v1') {
    return {
      device,
      mode: 'blocked_v1',
      packetSize: 0,
      productName: device.productName || 'MAD60 HE V1 (Blocked)',
      vendorId: device.vendorId,
      productId: device.productId,
    };
  }
  if (!hasExpectedUsageCollection(device, mode)) {
    return null;
  }
  const spec = HID_ENDPOINTS[mode];
  return {
    device,
    mode,
    packetSize: spec.packetSize,
    productName: device.productName || spec.label,
    vendorId: device.vendorId,
    productId: device.productId,
  };
}

const MODE_PRIORITY: Record<DeviceMode, number> = {
  bootloader: 0,
  custom: 1,
  stock: 2,
  blocked_v1: 3,
  disconnected: 4,
};

/**
 * Opens the browser WebHID picker filtered strictly by VID:PID AND
 * UsagePage/Usage (`0xFF60/0x0061`, `0xFFAB/0x00AB`, `0x00FF/0x0001`).
 *
 * Returns `null` if the user cancels the picker. Throws `BlockedV1DeviceError`
 * if a blocked MAD60 HE V1 PID (`0x1053..0x105D`) is ever returned.
 */
export async function requestKeyboardDevice(
  modeFilter?: ConnectableMode | readonly ConnectableMode[],
): Promise<DetectedDevice | null> {
  if (!isWebHidSupported()) {
    throw new Error('WebHID is not supported in this browser. Please use Chrome, Edge, Opera, or Brave.');
  }
  const filters = getFiltersForMode(modeFilter);
  const devices = await navigator.hid.requestDevice({ filters });
  if (!devices || devices.length === 0) {
    return null;
  }

  // Hard-reject any V1 PID even if somehow returned by a permissive environment.
  for (const d of devices) {
    if (d.vendorId === VID && isBlockedV1Pid(d.productId)) {
      throw new BlockedV1DeviceError(d.vendorId, d.productId);
    }
  }

  const matched = devices
    .map(toDetectedDevice)
    .filter((d): d is DetectedDevice => d !== null && d.mode !== 'blocked_v1')
    .sort((a, b) => MODE_PRIORITY[a.mode] - MODE_PRIORITY[b.mode]);

  if (matched.length === 0) {
    return null;
  }
  return matched[0];
}

/**
 * Scans previously authorized WebHID devices (`navigator.hid.getDevices()`) for
 * auto-reconnect on page load or after a firmware reboot.
 *
 * Sorted in empirical priority order matching `src/iap.rs`:
 *   `'bootloader'` > `'custom'` > `'stock'` > `'blocked_v1'`.
 */
export async function getAuthorizedDevices(): Promise<DetectedDevice[]> {
  if (!isWebHidSupported()) {
    return [];
  }
  const devices = await navigator.hid.getDevices();
  const detected: DetectedDevice[] = [];
  for (const d of devices) {
    const item = toDetectedDevice(d);
    if (item) {
      detected.push(item);
    }
  }
  detected.sort((a, b) => MODE_PRIORITY[a.mode] - MODE_PRIORITY[b.mode]);
  return detected;
}

/**
 * Returns the highest-priority authorized MAD60 HE V2 device, optionally
 * preferring a specific mode (e.g. `'bootloader'` or `'custom'` after reboot).
 */
export async function findBestAuthorizedDevice(
  preferredMode?: ConnectableMode,
): Promise<DetectedDevice | null> {
  const list = await getAuthorizedDevices();
  if (list.length === 0) {
    return null;
  }
  if (preferredMode) {
    const preferred = list.find((d) => d.mode === preferredMode);
    if (preferred) return preferred;
  }
  return list[0];
}

export interface HidEventHandlers {
  onConnect?: (device: DetectedDevice) => void;
  onDisconnect?: (device: DetectedDevice) => void;
}

/**
 * Subscribes to `navigator.hid` `connect` and `disconnect` events filtered to
 * MAD60 HE V2 interfaces (and blocked V1 detections). Returns an unsubscribe fn.
 */
export function subscribeHidEvents(handlers: HidEventHandlers): () => void {
  if (!isWebHidSupported()) {
    return () => {};
  }

  const handleConnect = (event: HIDConnectionEvent) => {
    const detected = toDetectedDevice(event.device);
    if (detected) {
      handlers.onConnect?.(detected);
    }
  };

  const handleDisconnect = (event: HIDConnectionEvent) => {
    const detected = toDetectedDevice(event.device);
    if (detected) {
      handlers.onDisconnect?.(detected);
    }
  };

  navigator.hid.addEventListener('connect', handleConnect);
  navigator.hid.addEventListener('disconnect', handleDisconnect);

  return () => {
    navigator.hid.removeEventListener('connect', handleConnect);
    navigator.hid.removeEventListener('disconnect', handleDisconnect);
  };
}
