import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { KEYS_61, KEY_COUNT } from '@/layout/keys61';
import {
  DOM_CODE_TO_KEY_INDEX,
  isWebHidSupported,
  type ConnectableMode,
} from '@/hid';
import {
  NATIVE_RELEASE_URL,
  hexToRgba,
  parseHexRgb,
  type BoardFinishId,
} from '@/theme/tokens';
import { Keyboard61, type KeyVisualMeta } from './Keyboard61';
import { Icon } from './Icon';

export interface LandingViewProps {
  connecting: boolean;
  errorMessage: string | null;
  boardFinish: BoardFinishId;
  onChangeBoardFinish: (finish: BoardFinishId) => void;
  accentHex: string;
  onConnect: () => void;
  onEnterDemo: (mode?: ConnectableMode) => void;
  onOpenUdevHelp: () => void;
}

const LANDING_ACTUATION_MM = 0.4;
const LANDING_MAX_TRAVEL_MM = 4.0;
const WASD_KEYS = new Set([16, 29, 30, 31]);

interface Ripple {
  x: number;
  y: number;
  bornAt: number;
}

export function LandingView({
  connecting,
  errorMessage,
  boardFinish,
  onChangeBoardFinish,
  accentHex,
  onConnect,
  onEnterDemo,
  onOpenUdevHelp,
}: LandingViewProps) {
  const webHidOk = isWebHidSupported();

  const [prefersReducedMotion, setPrefersReducedMotion] = useState<boolean>(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return false;
    }
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  });

  useEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return;
    }
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onChange = (e: MediaQueryListEvent) => setPrefersReducedMotion(e.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  // Interactive landing bench state: live 60 fps press depth + reactive accent wave
  const [depthsMm, setDepthsMm] = useState<readonly number[]>(() =>
    new Array<number>(KEY_COUNT).fill(0),
  );
  const [rgbColors, setRgbColors] = useState<
    readonly (readonly [number, number, number])[]
  >(() =>
    Array.from({ length: KEY_COUNT }, () => [0, 0, 0] as const),
  );
  const [selectedKey, setSelectedKey] = useState<number | null>(null);

  const heldKeysRef = useRef<Set<number>>(new Set());
  const currentDepthsRef = useRef<Float32Array>(new Float32Array(KEY_COUNT));
  const ripplesRef = useRef<Ripple[]>([]);
  const lastActiveKeyRef = useRef<number | null>(null);
  const accentRgbRef = useRef<[number, number, number]>(parseHexRgb(accentHex));
  const rafIdRef = useRef<number>(0);
  const lastTsRef = useRef<number>(0);
  const reducedMotionRef = useRef<boolean>(prefersReducedMotion);
  reducedMotionRef.current = prefersReducedMotion;

  useEffect(() => {
    accentRgbRef.current = parseHexRgb(accentHex);
  }, [accentHex]);

  const syncReducedMotionSnapshot = useCallback(() => {
    const [ar, ag, ab] = accentRgbRef.current;
    const held = heldKeysRef.current;
    const nextDepths = new Array<number>(KEY_COUNT);
    const nextRgb = new Array<readonly [number, number, number]>(KEY_COUNT);
    for (let i = 0; i < KEY_COUNT; i++) {
      const pressed = held.has(i);
      const d = pressed ? LANDING_MAX_TRAVEL_MM : 0;
      currentDepthsRef.current[i] = d;
      nextDepths[i] = d;
      nextRgb[i] = pressed
        ? ([Math.round(ar * 0.75), Math.round(ag * 0.75), Math.round(ab * 0.75)] as const)
        : ([0, 0, 0] as const);
    }
    setDepthsMm(nextDepths);
    setRgbColors(nextRgb);
  }, []);

  const stopRaf = useCallback(() => {
    if (rafIdRef.current !== 0) {
      window.cancelAnimationFrame(rafIdRef.current);
      rafIdRef.current = 0;
    }
  }, []);

  const ensureRafRunning = useCallback(() => {
    if (reducedMotionRef.current || rafIdRef.current !== 0) return;
    lastTsRef.current = performance.now();

    const tick = (now: number) => {
      rafIdRef.current = 0;
      if (reducedMotionRef.current) return;

      const dt = Math.min(0.05, Math.max(0.004, (now - lastTsRef.current) / 1000));
      lastTsRef.current = now;

      const cur = currentDepthsRef.current;
      const held = heldKeysRef.current;
      let anyDepthDelta = false;
      let anyDepthNonZero = false;

      // Exponential ease-out approach for tactile switch travel
      const pressFactor = 1 - Math.exp(-32 * dt);
      const releaseFactor = 1 - Math.exp(-18 * dt);

      for (let i = 0; i < KEY_COUNT; i++) {
        const target = held.has(i) ? LANDING_MAX_TRAVEL_MM : 0;
        const prev = cur[i];
        const next =
          target > prev
            ? prev + (target - prev) * pressFactor
            : prev + (target - prev) * releaseFactor;
        const snapped = next < 0.015 && target === 0 ? 0 : next;
        if (Math.abs(snapped - prev) > 0.002 || (snapped === 0 && prev !== 0)) {
          anyDepthDelta = true;
        }
        cur[i] = snapped;
        if (snapped > 0) anyDepthNonZero = true;
      }

      // Prune expired ripples (900 ms)
      const ripples = ripplesRef.current;
      let expiredRipple = false;
      while (ripples.length > 0 && now - ripples[0].bornAt > 900) {
        ripples.shift();
        expiredRipple = true;
      }

      const needsEmit = anyDepthDelta || expiredRipple || ripples.length > 0 || held.size > 0;
      if (needsEmit) {
        const [ar, ag, ab] = accentRgbRef.current;
        const nextDepths = new Array<number>(KEY_COUNT);
        const nextRgb = new Array<readonly [number, number, number]>(KEY_COUNT);

        for (let i = 0; i < KEY_COUNT; i++) {
          const d = cur[i];
          nextDepths[i] = d;
          const k = KEYS_61[i];
          const kx = k.x + k.width * 0.5;
          const ky = k.y + 0.5;

          let glow = (d / LANDING_MAX_TRAVEL_MM) * 0.95;

          for (let r = 0; r < ripples.length; r++) {
            const rip = ripples[r];
            const age = (now - rip.bornAt) / 1000;
            const radius = age * 14.5;
            const dist = Math.hypot(kx - rip.x, ky - rip.y);
            const band = Math.exp(-Math.pow((dist - radius) / 1.45, 2));
            const fade = Math.max(0, 1 - age / 0.85);
            glow = Math.max(glow, band * fade * 0.72);
          }

          if (glow > 0.02) {
            nextRgb[i] = [
              Math.round(ar * glow),
              Math.round(ag * glow),
              Math.round(ab * glow),
            ] as const;
          } else {
            nextRgb[i] = [0, 0, 0] as const;
          }
        }

        setDepthsMm(nextDepths);
        setRgbColors(nextRgb);
      }

      // Continue scheduling RAF ONLY while keys are held, depths are still settling, or ripples are alive
      if (held.size > 0 || anyDepthNonZero || ripples.length > 0) {
        rafIdRef.current = window.requestAnimationFrame(tick);
      }
    };

    rafIdRef.current = window.requestAnimationFrame(tick);
  }, []);

  const triggerKeyDown = useCallback(
    (idx: number) => {
      if (idx < 0 || idx >= KEY_COUNT) return;
      const wasHeld = heldKeysRef.current.has(idx);
      heldKeysRef.current.add(idx);
      lastActiveKeyRef.current = idx;
      if (prefersReducedMotion) {
        ripplesRef.current.length = 0;
        syncReducedMotionSnapshot();
        return;
      }
      if (!wasHeld) {
        const k = KEYS_61[idx];
        if (k) {
          ripplesRef.current.push({
            x: k.x + k.width * 0.5,
            y: k.y + 0.5,
            bornAt: performance.now(),
          });
          if (ripplesRef.current.length > 8) {
            ripplesRef.current.shift();
          }
        }
      }
      ensureRafRunning();
    },
    [ensureRafRunning, prefersReducedMotion, syncReducedMotionSnapshot],
  );

  const triggerKeyUp = useCallback(
    (idx: number) => {
      heldKeysRef.current.delete(idx);
      if (prefersReducedMotion) {
        syncReducedMotionSnapshot();
      } else {
        ensureRafRunning();
      }
    },
    [ensureRafRunning, prefersReducedMotion, syncReducedMotionSnapshot],
  );

  // Physical keyboard listener right on the landing stage
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const idx = DOM_CODE_TO_KEY_INDEX[e.code];
      if (idx === undefined) return;
      if (e.code === 'Space') {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag !== 'BUTTON' && tag !== 'A') e.preventDefault();
      }
      triggerKeyDown(idx);
    };
    const onKeyUp = (e: KeyboardEvent) => {
      const idx = DOM_CODE_TO_KEY_INDEX[e.code];
      if (idx === undefined) return;
      triggerKeyUp(idx);
    };
    const onBlur = () => {
      if (heldKeysRef.current.size === 0) return;
      heldKeysRef.current.clear();
      if (prefersReducedMotion) {
        syncReducedMotionSnapshot();
      } else {
        ensureRafRunning();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', onBlur);
    };
  }, [ensureRafRunning, prefersReducedMotion, syncReducedMotionSnapshot, triggerKeyDown, triggerKeyUp]);

  // Cancel any pending RAF on reduced-motion change or unmount
  useEffect(() => {
    if (prefersReducedMotion) {
      stopRaf();
      ripplesRef.current.length = 0;
      syncReducedMotionSnapshot();
    }
    return () => stopRaf();
  }, [prefersReducedMotion, stopRaf, syncReducedMotionSnapshot]);

  const keyMeta = useMemo<readonly KeyVisualMeta[]>(() => {
    return KEYS_61.map((k) => {
      const isWasd = WASD_KEYS.has(k.index);
      return {
        actuationMm: isWasd ? LANDING_ACTUATION_MM : 1.2,
        rtDownMm: isWasd ? 0.15 : 0,
        rtUpMm: isWasd ? 0.15 : 0,
        continuousRt: isWasd,
      };
    });
  }, []);

  // Determine active readout for the bottom bezel strip
  let activeReadoutIdx: number | null = null;
  let deepest = 0.04;
  for (let i = 0; i < KEY_COUNT; i++) {
    if (depthsMm[i] > deepest) {
      deepest = depthsMm[i];
      activeReadoutIdx = i;
    }
  }
  const activeKey = activeReadoutIdx !== null ? KEYS_61[activeReadoutIdx] : null;
  const activeDepth = activeReadoutIdx !== null ? depthsMm[activeReadoutIdx] : 0;
  const activeThreshold =
    activeKey && WASD_KEYS.has(activeKey.index) ? LANDING_ACTUATION_MM : 1.2;
  const activeActuated = activeKey !== null && activeDepth >= activeThreshold;

  const benchGlowStyle = useMemo(
    () => ({
      background: `radial-gradient(ellipse 64% 58% at 50% 48%, ${hexToRgba(accentHex, 0.055)} 0%, ${hexToRgba(accentHex, 0.015)} 45%, transparent 74%)`,
    }),
    [accentHex],
  );

  return (
    <div className="min-h-screen w-full bg-bg text-ink flex flex-col">
      {/* Minimal 52px top chrome */}
      <header className="h-[52px] shrink-0 border-b border-line-subtle bg-bg px-4 sm:px-8 flex items-center justify-between gap-4">
        <div className="flex items-center gap-2.5">
          <Icon name="leiifa-mark" size={20} className="text-accent" />
          <span className="font-display text-[15px] font-semibold tracking-[-0.02em] text-ink">
            Leiifa60 HE
          </span>
        </div>

        <div className="flex items-center gap-4 sm:gap-5 text-[12.5px]">
          <span className="font-mono text-[12px] text-faint">
            LeiifaMLv2 v2.12 · WebHID
          </span>
          <button
            type="button"
            onClick={onOpenUdevHelp}
            className="text-muted hover:text-ink transition-colors cursor-pointer"
          >
            Linux setup
          </button>
          <a
            href="https://github.com/Leiifa/Leiifa60-HE"
            target="_blank"
            rel="noopener noreferrer"
            title="Leiifa60 HE on GitHub"
            className="inline-flex items-center gap-1.5 text-muted hover:text-ink transition-colors"
          >
            <svg viewBox="0 0 16 16" className="h-[15px] w-[15px] shrink-0" fill="currentColor" aria-hidden="true">
              <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.6 7.6 0 0 1 4 0c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
            </svg>
            GitHub
          </a>
        </div>
      </header>

      {/* Main Precision Workbench Stage */}
      <main className="flex-1 flex flex-col justify-between max-w-[1200px] w-full mx-auto px-4 sm:px-8 pt-6 pb-5 gap-5">
        {/* Top Editorial Band (unboxed, directly on obsidian canvas) */}
        <section className="grid grid-cols-1 lg:grid-cols-12 items-end gap-5">
          <div className="lg:col-span-7">
            <h1 className="font-display text-[clamp(2.2rem,3.9vw,3.65rem)] font-bold tracking-[-0.03em] leading-[1.02] text-ink text-balance">
              Tune every <span className="text-accent">0.1 mm.</span>
            </h1>
            <p className="mt-2.5 max-w-[54ch] text-[15px] leading-[1.55] text-muted">
              Browser configurator and verified firmware updater for the MAD60 HE V2.
              Runs locally in Chromium with no install and no telemetry.
            </p>
          </div>

          <div className="lg:col-span-5 flex flex-col lg:items-end gap-2.5">
            {/* Inline Chromium check strip (only when WebHID missing) */}
            {!webHidOk && (
              <div className="w-full rounded-lg border border-warn-border bg-warn-bg/75 px-3 py-2 text-[12px] leading-snug text-[#F5D68E]">
                WebHID requires Chrome, Edge, or Brave. Try the interactive demo below or download the{' '}
                <a
                  href={NATIVE_RELEASE_URL}
                  target="_blank"
                  rel="noreferrer"
                  className="font-mono underline text-ink hover:text-accent"
                >
                  native Windows app
                </a>
                .
              </div>
            )}

            {/* Inline connection error strip */}
            {errorMessage && (
              <div className="w-full rounded-lg border border-bad-border bg-bad-bg/80 px-3 py-2 text-[12px] leading-snug text-[#FCA5A5]">
                {errorMessage}
              </div>
            )}

            {/* Strictly 2 Primary Hero CTAs */}
            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                disabled={!webHidOk || connecting}
                onClick={onConnect}
                className="inline-flex h-11 items-center gap-2.5 rounded-[10px] bg-accent px-5 text-[14px] font-semibold text-on-accent shadow-[0_2px_0_rgba(0,0,0,0.4),0_8px_20px_rgba(0,0,0,0.35)] transition-[transform,background-color] duration-150 hover:bg-accent-hover hover:-translate-y-[1px] active:translate-y-0 motion-reduce:transition-none motion-reduce:hover:translate-y-0 cursor-pointer disabled:opacity-45 disabled:pointer-events-none"
              >
                <Icon name="keyboard" size={16} />
                <span>
                  {connecting ? 'Selecting USB device...' : 'Connect keyboard'}
                </span>
              </button>

              <button
                type="button"
                onClick={() => onEnterDemo('custom')}
                className="inline-flex h-11 items-center gap-2 rounded-[10px] border border-[#272E3D] bg-[#141820] px-4 text-[13.5px] font-medium text-ink transition-colors hover:border-[#394256] hover:bg-[#1B212D] cursor-pointer"
              >
                <span>Try interactive demo</span>
              </button>
            </div>

            {/* Single subtle secondary link for Stock / Bootloader preview */}
            <div className="text-[12px] text-faint">
              <button
                type="button"
                onClick={() => onEnterDemo('stock')}
                className="text-muted hover:text-accent underline decoration-line underline-offset-4 transition-colors cursor-pointer"
              >
                Preview Stock HE 1.01 and recovery flow
              </button>
            </div>
          </div>
        </section>

        {/* Centerpiece Interactive 61-Key Instrument Stage */}
        <section className="relative flex flex-col items-center w-full">
          {/* Subtle grounded radial bench illumination behind chassis */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -inset-x-6 -inset-y-4"
            style={benchGlowStyle}
          />

          <div className="relative z-10 w-full max-w-[1000px]">
            <Keyboard61
              mode="telemetry"
              finish={boardFinish}
              accentHex={accentHex}
              depthsMm={depthsMm}
              maxTravelMm={LANDING_MAX_TRAVEL_MM}
              keyMeta={keyMeta}
              selectedKeyIndex={selectedKey}
              onSelectKey={setSelectedKey}
              onKeyPressStart={triggerKeyDown}
              onKeyPressEnd={triggerKeyUp}
              rgbColors={rgbColors}
              rgbBrightness={0.65}
            />

            {/* Single integrated bezel strip beneath keyboard */}
            <div className="mt-3.5 flex flex-wrap items-center justify-between gap-3 border-t border-line-subtle pt-3">
              <div className="flex items-center gap-2.5 font-mono text-[12px] tabular-nums">
                <span
                  className={`h-2 w-2 rounded-full transition-colors ${
                    activeActuated
                      ? 'bg-accent'
                      : activeKey
                      ? 'bg-muted'
                      : 'bg-ok'
                  }`}
                />
                {activeKey ? (
                  <span className="text-ink">
                    <strong className="font-semibold">{activeKey.shortLabel}</strong>
                    <span className="mx-2 text-[#3A4356]">·</span>
                    <span>{activeDepth.toFixed(2)} mm</span>
                    <span className="mx-2 text-[#3A4356]">·</span>
                    <span
                      className={
                        activeActuated ? 'text-accent font-semibold' : 'text-muted'
                      }
                    >
                      {activeActuated ? 'ACTUATED' : 'TRAVELING'}
                    </span>
                  </span>
                ) : (
                  <span className="text-muted">
                    Press any key to test live key travel · 0.40 mm actuation
                  </span>
                )}
              </div>

              <div className="flex items-center gap-3 text-[12px]">
                <span className="text-muted">Chassis</span>
                <div className="inline-flex items-center gap-2 font-medium">
                  <button
                    type="button"
                    onClick={() => onChangeBoardFinish('black')}
                    className={`cursor-pointer transition-colors ${
                      boardFinish === 'black'
                        ? 'text-ink underline decoration-accent decoration-2'
                        : 'text-faint hover:text-ink'
                    }`}
                  >
                    Black
                  </button>
                  <span className="text-[#2E3545]" aria-hidden="true">
                    /
                  </span>
                  <button
                    type="button"
                    onClick={() => onChangeBoardFinish('white')}
                    className={`cursor-pointer transition-colors ${
                      boardFinish === 'white'
                        ? 'text-ink underline decoration-accent decoration-2'
                        : 'text-faint hover:text-ink'
                    }`}
                  >
                    White
                  </button>
                </div>
              </div>
            </div>
          </div>
        </section>

        {/* Bottom spec and compatibility ledger */}
        <footer className="border-t border-line-subtle pt-4 flex flex-col gap-3">
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-x-6 gap-y-3 text-[12px] leading-[1.5]">
            <div>
              <div className="font-mono font-medium text-ink">
                4,044 Hz Hall scan
              </div>
              <div className="text-muted">
                0.10-4.00 mm actuation · Continuous Rapid Trigger
              </div>
            </div>

            <div>
              <div className="font-medium text-ink">V2 hardware lock</div>
              <div className="text-muted">
                Detects MAD60 HE V2 and blocks incompatible V1 boards.
              </div>
            </div>

            <div>
              <div className="font-medium text-ink">Protected recovery</div>
              <div className="text-muted">
                Writes only main firmware and leaves factory recovery untouched.
              </div>
            </div>

            <div>
              <div className="font-medium text-ink">Before connecting</div>
              <div className="text-muted">
                Close other keyboard configurators first ·{' '}
                <button
                  type="button"
                  onClick={onOpenUdevHelp}
                  className="text-accent hover:underline cursor-pointer"
                >
                  Linux permissions
                </button>
              </div>
            </div>
          </div>

          <details className="text-[11.5px] text-faint">
            <summary className="inline-flex items-center gap-1.5 cursor-pointer hover:text-muted select-none">
              <span>Supported USB IDs and technical details</span>
            </summary>
            <div className="mt-1.5 flex flex-wrap gap-x-5 gap-y-1 font-mono text-[11px] text-muted">
              <span>373B:1123 LeiifaMLv2 · 373B:1122 Stock HE 1.01 · 373B:210D Recovery · V1 1053-105D blocked</span>
              <span>App load base 0x08010000 · 32 KB factory recovery untouched</span>
              <span>Close leiifa60-he.exe, madctl, and hub.f.gg before connecting</span>
            </div>
          </details>
        </footer>
      </main>
    </div>
  );
}
