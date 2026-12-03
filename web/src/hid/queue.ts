/**
 * Single-flight WebHID transport abstraction and command queue.
 *
 * CRITICAL WebHID framing invariant:
 *   Unlike native hidapi (which expects a 33- or 65-byte buffer with a leading
 *   0x00 report-ID byte), WebHID passes `reportId = 0` separately to
 *   `device.sendReport(0, payload)` and expects the payload to be the EXACT
 *   report length (32 bytes for Stock HE 1.01, 64 bytes for IAP & Custom libhmk)
 *   with NO extra leading 0x00 byte.
 */

export type InputReportListener = (reportId: number, data: Uint8Array) => void;

/**
 * Mockable HID transport interface shared across Custom libhmk, DuckBread IAP
 * flasher, Stock HE 1.01 client, and Vitest unit tests.
 */
export interface HidTransport {
  readonly packetSize: number;
  readonly vendorId: number;
  readonly productId: number;
  readonly productName: string;
  readonly opened: boolean;
  open(): Promise<void>;
  close(): Promise<void>;
  sendReport(reportId: number, data: Uint8Array): Promise<void>;
  addInputReportListener(listener: InputReportListener): () => void;
}

export interface TransactOptions {
  /** Predicate to match the expected reply report. Defaults to `reply[0] === payload[0]`. */
  match?: (reply: Uint8Array) => boolean;
  /** Maximum time in ms to wait for a matching `inputreport`. Defaults to `1500`. */
  timeoutMs?: number;
  /** Optional human-readable label for timeout/framing errors. */
  label?: string;
}

export interface SendNoReplyOptions {
  /**
   * When true, swallows expected USB disconnect errors (`NetworkError`,
   * `InvalidStateError`, device disconnected) triggered by reboot commands such
   * as `AA 96`, `96 96 96 98`, `96 96 96 97`, or `libhmk` `0x01`/`0x02`.
   */
  ignoreDisconnectError?: boolean;
  /** Optional label for error reporting. */
  label?: string;
}

/**
 * Pads a command payload to the exact WebHID report size with trailing `0x00`
 * bytes — strictly WITHOUT adding a leading report-ID byte.
 */
export function frameHidPayload(payload: Uint8Array | readonly number[], packetSize: number): Uint8Array<ArrayBuffer> {
  if (packetSize <= 0) {
    throw new RangeError(`Invalid HID packetSize: ${packetSize}`);
  }
  const len = payload.length;
  if (len === 0) {
    throw new Error('Cannot send empty HID command payload');
  }
  if (len > packetSize) {
    throw new Error(`HID payload length ${len} exceeds report packetSize ${packetSize}`);
  }
  const buf = new ArrayBuffer(packetSize);
  const frame = new Uint8Array(buf);
  if (payload instanceof Uint8Array) {
    frame.set(payload, 0);
  } else {
    for (let i = 0; i < len; i++) {
      frame[i] = payload[i] & 0xff;
    }
  }
  return frame;
}

/**
 * Returns true if an error represents an expected USB disconnect during a
 * firmware reboot / bootloader jump (`AA 96`, `96 96 96 98`, `96 96 96 97`, etc.).
 */
export function isExpectedDisconnectError(err: unknown): boolean {
  if (!err || typeof err !== 'object') {
    return false;
  }
  const name = 'name' in err && typeof err.name === 'string' ? err.name : '';
  const message = 'message' in err && typeof err.message === 'string' ? err.message.toLowerCase() : '';
  if (name === 'NetworkError' || name === 'InvalidStateError' || name === 'NotAllowedError') {
    return true;
  }
  return (
    message.includes('disconnect') ||
    message.includes('closed') ||
    message.includes('transfer') ||
    message.includes('device was removed') ||
    message.includes('failed to write the report')
  );
}

/**
 * Real browser WebHID transport wrapping a W3C `HIDDevice`.
 */
export class WebHidTransport implements HidTransport {
  readonly device: HIDDevice;
  readonly packetSize: number;

  constructor(device: HIDDevice, packetSize: number) {
    if (packetSize !== 32 && packetSize !== 64) {
      throw new RangeError(`Unsupported MAD60 HID packetSize ${packetSize} (expected 32 or 64)`);
    }
    this.device = device;
    this.packetSize = packetSize;
  }

  get vendorId(): number {
    return this.device.vendorId;
  }

  get productId(): number {
    return this.device.productId;
  }

  get productName(): string {
    return this.device.productName || 'MAD60 HE V2';
  }

  get opened(): boolean {
    return this.device.opened;
  }

  async open(): Promise<void> {
    if (!this.device.opened) {
      await this.device.open();
    }
  }

  async close(): Promise<void> {
    if (this.device.opened) {
      await this.device.close();
    }
  }

  async sendReport(reportId: number, data: Uint8Array): Promise<void> {
    if (data.byteLength !== this.packetSize) {
      throw new Error(
        `WebHID sendReport expected exact ${this.packetSize} bytes (no leading report-ID byte), got ${data.byteLength}`,
      );
    }
    // Copy into an ArrayBuffer-backed Uint8Array for strict TS DOM BufferSource compatibility.
    const out = new Uint8Array(new ArrayBuffer(data.byteLength));
    out.set(data);
    await this.device.sendReport(reportId, out);
  }

  addInputReportListener(listener: InputReportListener): () => void {
    const handler = (event: HIDInputReportEvent) => {
      const view = event.data;
      const bytes = new Uint8Array(view.byteLength);
      bytes.set(new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
      listener(event.reportId, bytes);
    };
    this.device.addEventListener('inputreport', handler);
    return () => {
      this.device.removeEventListener('inputreport', handler);
    };
  }
}

/**
 * Single-flight async HID command queue.
 *
 * Guarantees:
 * - Strictly 1 HID command in flight at a time (FIFO serialization).
 * - Exact packetSize framing (`reportId = 0`, zero-padded, NO leading 0x00 byte).
 * - `inputreport` listener is attached BEFORE `sendReport(0, frame)` and always
 *   cleaned up on reply, error, or timeout.
 * - `withExclusiveLock(fn)` hard-pauses 60 Hz depth polling and drains any
 *   in-flight poll before running `fn` (deadlock-free when `fn` calls `transact`
 *   or `sendNoReply` on the same queue).
 */
export class HidCommandQueue {
  readonly transport: HidTransport;
  private flightTail: Promise<void> = Promise.resolve();
  private exclusiveTail: Promise<void> = Promise.resolve();
  private exclusiveDepth = 0;
  private manualPauseDepth = 0;
  private inFlight = 0;

  constructor(transport: HidTransport) {
    this.transport = transport;
  }

  get packetSize(): number {
    return this.transport.packetSize;
  }

  /** True whenever an exclusive lock or manual pause is active (60 Hz polling must skip). */
  get pollingPaused(): boolean {
    return this.exclusiveDepth > 0 || this.manualPauseDepth > 0;
  }

  /** Current number of commands actively in flight (always 0 or 1). */
  get activeInFlight(): number {
    return this.inFlight;
  }

  /** Manually increment polling pause ref-count. Returns a release callback. */
  pausePolling(): () => void {
    this.manualPauseDepth += 1;
    let released = false;
    return () => {
      if (!released) {
        released = true;
        this.manualPauseDepth = Math.max(0, this.manualPauseDepth - 1);
      }
    };
  }

  /**
   * Run `fn` with 60 Hz polling hard-paused and serialized against other
   * exclusive operations (e.g. writes, calibration, stock backup, IAP flashing).
   * Waits for any currently in-flight command to finish before invoking `fn`.
   */
  async withExclusiveLock<T>(fn: () => Promise<T>): Promise<T> {
    const prevExclusive = this.exclusiveTail;
    let releaseExclusive!: () => void;
    this.exclusiveTail = new Promise<void>((resolve) => {
      releaseExclusive = resolve;
    });

    // Immediately pause polling while waiting to acquire the exclusive section.
    this.exclusiveDepth += 1;
    try {
      await prevExclusive;
      // Drain any single in-flight poll packet before starting the exclusive operation.
      await this.flightTail;
      return await fn();
    } finally {
      // Wait for any commands issued inside `fn` to settle before releasing.
      await this.flightTail;
      this.exclusiveDepth = Math.max(0, this.exclusiveDepth - 1);
      releaseExclusive();
    }
  }

  private enqueueFlight<T>(task: () => Promise<T>): Promise<T> {
    const run = this.flightTail.then(async () => {
      this.inFlight += 1;
      try {
        return await task();
      } finally {
        this.inFlight -= 1;
      }
    });
    // Keep flightTail always resolved so one failed command never wedges the queue.
    this.flightTail = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  }

  /**
   * Send a command framed to exact `packetSize` with `reportId = 0`, then wait
   * for the first `inputreport` matching `options.match` (default: `reply[0] === payload[0]`).
   */
  transact(payload: Uint8Array | readonly number[], options: TransactOptions = {}): Promise<Uint8Array> {
    const frame = frameHidPayload(payload, this.transport.packetSize);
    const expectedCmd = frame[0];
    const match = options.match ?? ((reply: Uint8Array) => reply.length > 0 && reply[0] === expectedCmd);
    const timeoutMs = options.timeoutMs ?? 1500;
    const label = options.label ?? `HID cmd 0x${expectedCmd.toString(16).padStart(2, '0').toUpperCase()}`;

    return this.enqueueFlight(async () => {
      if (!this.transport.opened) {
        await this.transport.open();
      }

      return await new Promise<Uint8Array>((resolve, reject) => {
        let settled = false;
        let timer: ReturnType<typeof setTimeout> | null = null;
        let unsubscribe: (() => void) | null = null;

        const cleanup = () => {
          if (timer !== null) {
            clearTimeout(timer);
            timer = null;
          }
          if (unsubscribe !== null) {
            const unsub = unsubscribe;
            unsubscribe = null;
            unsub();
          }
        };

        const finishOk = (reply: Uint8Array) => {
          if (settled) return;
          settled = true;
          cleanup();
          resolve(reply);
        };

        const finishErr = (err: unknown) => {
          if (settled) return;
          settled = true;
          cleanup();
          reject(err instanceof Error ? err : new Error(String(err)));
        };

        // Attach listener BEFORE sendReport so fast replies never race.
        unsubscribe = this.transport.addInputReportListener((_reportId, data) => {
          try {
            if (match(data)) {
              finishOk(data);
            }
          } catch (err) {
            finishErr(err);
          }
        });

        timer = setTimeout(() => {
          finishErr(new Error(`${label}: timed out after ${timeoutMs} ms waiting for HID reply`));
        }, timeoutMs);

        this.transport.sendReport(0, frame).catch((err) => {
          finishErr(err);
        });
      });
    });
  }

  /**
   * Send a one-way command without waiting for a reply (e.g. `AA 96`, `96 96 96 98`,
   * `96 96 96 97`, `libhmk` `0x01`/`0x02` reboot/bootloader commands).
   */
  sendNoReply(payload: Uint8Array | readonly number[], options: SendNoReplyOptions = {}): Promise<void> {
    const frame = frameHidPayload(payload, this.transport.packetSize);
    const ignoreDisconnectError = options.ignoreDisconnectError ?? false;

    return this.enqueueFlight(async () => {
      if (!this.transport.opened) {
        await this.transport.open();
      }
      try {
        await this.transport.sendReport(0, frame);
      } catch (err) {
        if (ignoreDisconnectError && isExpectedDisconnectError(err)) {
          return;
        }
        throw err;
      }
    });
  }
}
