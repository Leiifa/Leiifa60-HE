/**
 * Browser safety guards for firmware flashing and destructive operations:
 * - Screen Wake Lock with automatic re-acquire on `document` `visibilitychange`
 * - Best-effort Battery API guard (blocks ONLY when `!charging && level <= 0.20`)
 * - `beforeunload` tab-close lock
 */

export interface WakeLockGuard {
  /** Whether the guard is currently active (will hold & re-acquire wake lock). */
  readonly active: boolean;
  /** Whether a WakeLockSentinel is currently held by the browser. */
  readonly acquired: boolean;
  /** Releases the wake lock and detaches the `visibilitychange` listener. */
  release(): Promise<void>;
}

/**
 * Acquires a Screen Wake Lock (`navigator.wakeLock.request('screen')`) and
 * automatically re-acquires it whenever the page becomes visible again while
 * active. Gracefully degrades to a no-op guard on unsupported browsers.
 */
export async function acquireWakeLock(): Promise<WakeLockGuard> {
  let active = true;
  let sentinel: WakeLockSentinel | null = null;

  const hasWakeLock =
    typeof navigator !== 'undefined' &&
    'wakeLock' in navigator &&
    typeof navigator.wakeLock?.request === 'function';

  const requestSentinel = async () => {
    if (!active || !hasWakeLock) return;
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
    try {
      sentinel = await navigator.wakeLock.request('screen');
      sentinel.addEventListener('release', () => {
        if (sentinel && sentinel.released) {
          sentinel = null;
        }
      });
    } catch {
      // Browser may deny wake lock (e.g., low power mode or non-secure context).
      sentinel = null;
    }
  };

  const onVisibilityChange = () => {
    if (active && typeof document !== 'undefined' && document.visibilityState === 'visible') {
      void requestSentinel();
    }
  };

  await requestSentinel();

  if (typeof document !== 'undefined' && hasWakeLock) {
    document.addEventListener('visibilitychange', onVisibilityChange);
  }

  return {
    get active(): boolean {
      return active;
    },
    get acquired(): boolean {
      return sentinel !== null && !sentinel.released;
    },
    async release(): Promise<void> {
      if (!active) return;
      active = false;
      if (typeof document !== 'undefined' && hasWakeLock) {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
      if (sentinel) {
        const current = sentinel;
        sentinel = null;
        try {
          await current.release();
        } catch {
          // Ignore release errors if browser already released the sentinel.
        }
      }
    },
  };
}

export interface BatteryCheckResult {
  /** `true` if safe to flash (or battery status unavailable / desktop / AC power). */
  readonly ok: boolean;
  /** `'ac' | 'battery_ok' | 'battery_low' | 'unknown'` */
  readonly status: 'ac' | 'battery_ok' | 'battery_low' | 'unknown';
  /** Battery level `0..1` if reported by the browser, otherwise `null`. */
  readonly level: number | null;
  /** Charging state if reported by the browser, otherwise `null`. */
  readonly charging: boolean | null;
  /** Human-readable status or blocking reason. */
  readonly message: string;
}

interface BatteryManagerLike {
  readonly charging: boolean;
  readonly level: number;
}

interface NavigatorWithBattery extends Navigator {
  getBattery?: () => Promise<BatteryManagerLike>;
}

/**
 * Best-effort Battery API guard matching `src/iap.rs` (`check_power_safety`).
 *
 * Blocks ONLY when `navigator.getBattery` exists AND `charging === false` AND
 * `level <= 0.20`. Returns `ok: true` with `status: 'unknown'` on browsers
 * without Battery API (Brave, desktop environments, SSR/Node).
 */
export async function checkBatteryForFlash(): Promise<BatteryCheckResult> {
  const nav = typeof navigator !== 'undefined' ? (navigator as NavigatorWithBattery) : undefined;
  if (!nav || typeof nav.getBattery !== 'function') {
    return {
      ok: true,
      status: 'unknown',
      level: null,
      charging: null,
      message: 'Power status unavailable (desktop or privacy browser) — proceeding.',
    };
  }

  try {
    const battery = await nav.getBattery();
    const charging = Boolean(battery.charging);
    const level = typeof battery.level === 'number' && Number.isFinite(battery.level) ? battery.level : 1;
    const pct = Math.round(level * 100);

    if (!charging && level <= 0.2) {
      return {
        ok: false,
        status: 'battery_low',
        level,
        charging,
        message: `Battery is at ${pct}% (<= 20%) without AC power. Plug in AC power before flashing.`,
      };
    }

    if (charging) {
      return {
        ok: true,
        status: 'ac',
        level,
        charging,
        message: `AC power connected (battery ${pct}%).`,
      };
    }

    return {
      ok: true,
      status: 'battery_ok',
      level,
      charging,
      message: `Battery power at ${pct}% (AC power recommended).`,
    };
  } catch {
    return {
      ok: true,
      status: 'unknown',
      level: null,
      charging: null,
      message: 'Battery API unavailable — proceeding.',
    };
  }
}

/**
 * Installs a `window` `beforeunload` guard that prompts the user if they try
 * to close or reload the tab during a firmware flash. Returns a cleanup fn.
 */
export function enableBeforeUnloadLock(
  warningText = 'Firmware flashing is in progress. Closing this tab may interrupt flashing.',
): () => void {
  if (typeof window === 'undefined' || typeof window.addEventListener !== 'function') {
    return () => {};
  }

  const handler = (event: BeforeUnloadEvent) => {
    event.preventDefault();
    // Standard cross-browser trigger for the native leave-page confirmation dialog.
    event.returnValue = warningText;
    return warningText;
  };

  window.addEventListener('beforeunload', handler);
  return () => {
    window.removeEventListener('beforeunload', handler);
  };
}
