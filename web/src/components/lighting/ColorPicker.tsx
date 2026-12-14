import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react';
import type { RgbColor } from '@/hid/libhmk';
import { Icon } from '@/components/Icon';
import { CapsLabel } from '@/components/ui';
import {
  STUDIO_SWATCHES,
  hexToRgb,
  hsvToRgb,
  rgbEqual,
  rgbToHex,
  rgbToHsv,
} from './rgbEngine';

export interface ColorPickerProps {
  color: RgbColor;
  onChange: (next: RgbColor) => void;
  disabled?: boolean;
  /** Optional eyedropper action (used in Per-Key Paint mode). */
  canEyedrop?: boolean;
  onEyedrop?: () => void;
}

/**
 * Desktop-parity HSV Color Picker matching `studio_colours_card` in `libhmk_ui.rs`:
 * Saturation/Value pad, Rainbow Hue bar, Eyedropper, HEX/RGB mode switch, and 12 Quick Colours.
 */
export function ColorPicker({
  color,
  onChange,
  disabled = false,
  canEyedrop = false,
  onEyedrop,
}: ColorPickerProps) {
  const [hsv, setHsv] = useState(() => rgbToHsv(color));
  const [hexMode, setHexMode] = useState(true);
  const [hexInput, setHexInput] = useState(() => rgbToHex(color));
  const [hexFocused, setHexFocused] = useState(false);

  const svRef = useRef<HTMLDivElement | null>(null);
  const hueRef = useRef<HTMLDivElement | null>(null);
  const lastCommittedRef = useRef<RgbColor>(color);
  const hsvRef = useRef(hsv);
  hsvRef.current = hsv;
  const svRafRef = useRef<number>(0);
  const svPendingRef = useRef<{ x: number; y: number } | null>(null);
  const hueRafRef = useRef<number>(0);
  const huePendingRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (svRafRef.current !== 0) window.cancelAnimationFrame(svRafRef.current);
      if (hueRafRef.current !== 0) window.cancelAnimationFrame(hueRafRef.current);
    };
  }, []);

  // Sync external color changes (e.g. slot switch, preset, undo/redo) while preserving hue when dark/grey
  useEffect(() => {
    if (!rgbEqual(color, lastCommittedRef.current)) {
      lastCommittedRef.current = color;
      setHsv((prev) => {
        const next = rgbToHsv(color);
        return {
          h: next.s < 0.01 ? prev.h : next.h,
          s: next.s,
          v: next.v,
        };
      });
    }
    if (!hexFocused) {
      setHexInput(rgbToHex(color));
    }
  }, [color, hexFocused]);

  const emitHsv = useCallback(
    (h: number, s: number, v: number) => {
      const clampedH = ((h % 360) + 360) % 360;
      const clampedS = Math.max(0, Math.min(1, s));
      const clampedV = Math.max(0, Math.min(1, v));
      setHsv({ h: clampedH, s: clampedS, v: clampedV });
      const rgb = hsvToRgb(clampedH, clampedS, clampedV);
      lastCommittedRef.current = rgb;
      if (!hexFocused) setHexInput(rgbToHex(rgb));
      onChange(rgb);
    },
    [hexFocused, onChange],
  );

  const updateSvFromClient = useCallback(
    (clientX: number, clientY: number) => {
      const el = svRef.current;
      if (!el || disabled) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      const s = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      const v = Math.max(0, Math.min(1, 1 - (clientY - rect.top) / rect.height));
      emitHsv(hsvRef.current.h, s, v);
    },
    [disabled, emitHsv],
  );

  const scheduleSvMove = useCallback(
    (clientX: number, clientY: number) => {
      svPendingRef.current = { x: clientX, y: clientY };
      if (svRafRef.current !== 0) return;
      svRafRef.current = window.requestAnimationFrame(() => {
        svRafRef.current = 0;
        const pt = svPendingRef.current;
        svPendingRef.current = null;
        if (pt) updateSvFromClient(pt.x, pt.y);
      });
    },
    [updateSvFromClient],
  );

  const flushSvMove = useCallback(() => {
    if (svRafRef.current !== 0) {
      window.cancelAnimationFrame(svRafRef.current);
      svRafRef.current = 0;
    }
    const pt = svPendingRef.current;
    svPendingRef.current = null;
    if (pt) updateSvFromClient(pt.x, pt.y);
  }, [updateSvFromClient]);

  const updateHueFromClient = useCallback(
    (clientX: number) => {
      const el = hueRef.current;
      if (!el || disabled) return;
      const rect = el.getBoundingClientRect();
      if (rect.width <= 0) return;
      const frac = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      emitHsv(frac * 360, hsvRef.current.s, hsvRef.current.v);
    },
    [disabled, emitHsv],
  );

  const scheduleHueMove = useCallback(
    (clientX: number) => {
      huePendingRef.current = clientX;
      if (hueRafRef.current !== 0) return;
      hueRafRef.current = window.requestAnimationFrame(() => {
        hueRafRef.current = 0;
        const x = huePendingRef.current;
        huePendingRef.current = null;
        if (x !== null) updateHueFromClient(x);
      });
    },
    [updateHueFromClient],
  );

  const flushHueMove = useCallback(() => {
    if (hueRafRef.current !== 0) {
      window.cancelAnimationFrame(hueRafRef.current);
      hueRafRef.current = 0;
    }
    const x = huePendingRef.current;
    huePendingRef.current = null;
    if (x !== null) updateHueFromClient(x);
  }, [updateHueFromClient]);

  const pureHue = hsvToRgb(hsv.h, 1, 1);
  const pureHueCss = `rgb(${pureHue.r}, ${pureHue.g}, ${pureHue.b})`;
  const currentCss = `rgb(${color.r}, ${color.g}, ${color.b})`;

  const handleChannelChange = (ch: 'r' | 'g' | 'b', raw: string) => {
    const parsed = Number.parseInt(raw, 10);
    const val = Number.isNaN(parsed) ? 0 : Math.max(0, Math.min(255, parsed));
    const next: RgbColor = { ...color, [ch]: val };
    lastCommittedRef.current = next;
    setHsv(rgbToHsv(next));
    setHexInput(rgbToHex(next));
    onChange(next);
  };

  const commitHex = (raw: string) => {
    const parsed = hexToRgb(raw);
    if (parsed) {
      lastCommittedRef.current = parsed;
      setHsv(rgbToHsv(parsed));
      setHexInput(rgbToHex(parsed));
      onChange(parsed);
    } else {
      setHexInput(rgbToHex(color));
    }
  };

  const svValueText = `${rgbToHex(color)}, saturation ${Math.round(hsv.s * 100)}%, brightness ${Math.round(hsv.v * 100)}%`;
  const hueValueText = `${Math.round(hsv.h)}° (${rgbToHex(pureHue)})`;

  const handleSvKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (disabled) return;
    const step = e.shiftKey ? 0.1 : 0.01;
    switch (e.key) {
      case 'ArrowLeft':
        e.preventDefault();
        emitHsv(hsv.h, hsv.s - step, hsv.v);
        break;
      case 'ArrowRight':
        e.preventDefault();
        emitHsv(hsv.h, hsv.s + step, hsv.v);
        break;
      case 'ArrowUp':
        e.preventDefault();
        emitHsv(hsv.h, hsv.s, hsv.v + step);
        break;
      case 'ArrowDown':
        e.preventDefault();
        emitHsv(hsv.h, hsv.s, hsv.v - step);
        break;
      case 'Home':
        e.preventDefault();
        emitHsv(hsv.h, 0, hsv.v);
        break;
      case 'End':
        e.preventDefault();
        emitHsv(hsv.h, 1, hsv.v);
        break;
    }
  };

  const handleHueKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (disabled) return;
    const step = e.shiftKey ? 10 : 1;
    switch (e.key) {
      case 'ArrowLeft':
      case 'ArrowDown':
        e.preventDefault();
        emitHsv(Math.max(0, hsv.h - step), hsv.s, hsv.v);
        break;
      case 'ArrowRight':
      case 'ArrowUp':
        e.preventDefault();
        emitHsv(Math.min(359, hsv.h + step), hsv.s, hsv.v);
        break;
      case 'Home':
        e.preventDefault();
        emitHsv(0, hsv.s, hsv.v);
        break;
      case 'End':
        e.preventDefault();
        emitHsv(359, hsv.s, hsv.v);
        break;
    }
  };

  return (
    <div
      className={`flex flex-col gap-2.5 w-full select-none ${
        disabled ? 'opacity-45 pointer-events-none' : ''
      }`}
    >
      {/* Saturation / Value 2D Pad */}
      <div
        ref={svRef}
        role="slider"
        aria-label="Color saturation and brightness"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(hsv.s * 100)}
        aria-valuetext={svValueText}
        tabIndex={disabled ? -1 : 0}
        onKeyDown={handleSvKeyDown}
        onPointerDown={(e) => {
          if (disabled) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          updateSvFromClient(e.clientX, e.clientY);
        }}
        onPointerMove={(e) => {
          if (disabled || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
          scheduleSvMove(e.clientX, e.clientY);
        }}
        onPointerUp={flushSvMove}
        onPointerCancel={flushSvMove}
        className="relative w-full h-[140px] rounded-lg overflow-hidden cursor-crosshair border border-line-subtle focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-[#0D0F13]"
        style={{ backgroundColor: pureHueCss }}
      >
        <div
          className="absolute inset-0 pointer-events-none"
          style={{
            background: 'linear-gradient(90deg, #ffffff 0%, rgba(255,255,255,0) 100%)',
          }}
        />
        <div
          className="absolute inset-0 pointer-events-none"
          style={{
            background: 'linear-gradient(180deg, rgba(0,0,0,0) 0%, #000000 100%)',
          }}
        />
        <div
          className="absolute w-3.5 h-3.5 rounded-full border-2 border-white shadow-md pointer-events-none -translate-x-1/2 -translate-y-1/2"
          style={{
            left: `${hsv.s * 100}%`,
            top: `${(1 - hsv.v) * 100}%`,
            backgroundColor: currentCss,
          }}
        />
      </div>

      {/* Eyedropper + Hue Bar */}
      <div className="flex items-center gap-2">
        <button
          type="button"
          disabled={!canEyedrop || disabled}
          onClick={onEyedrop}
          aria-label="Pick color from screen"
          title={
            canEyedrop
              ? 'Sample color from selected key'
              : 'Select a key in Per-Key Paint mode to sample its color'
          }
          className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 focus-visible:ring-offset-[#0D0F13] ${
            canEyedrop && !disabled
              ? 'border-line bg-field text-ink hover:bg-panel-hi cursor-pointer'
              : 'border-line-subtle bg-field text-faint opacity-50 cursor-not-allowed'
          }`}
        >
          <Icon name="eyedropper" size={16} />
        </button>

        <div
          ref={hueRef}
          role="slider"
          aria-label="Color hue"
          aria-valuemin={0}
          aria-valuemax={359}
          aria-valuenow={Math.round(hsv.h)}
          aria-valuetext={hueValueText}
          tabIndex={disabled ? -1 : 0}
          onKeyDown={handleHueKeyDown}
          onPointerDown={(e) => {
            if (disabled) return;
            e.currentTarget.setPointerCapture(e.pointerId);
            updateHueFromClient(e.clientX);
          }}
          onPointerMove={(e) => {
            if (disabled || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
            scheduleHueMove(e.clientX);
          }}
          onPointerUp={flushHueMove}
          onPointerCancel={flushHueMove}
          className="relative flex-1 h-5 flex items-center rounded-full cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-[#0D0F13]"
        >
          <div
            className="w-full h-3 rounded-full border border-white/10"
            style={{
              background:
                'linear-gradient(90deg, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)',
            }}
          />
          <div
            className="absolute w-4 h-4 rounded-full bg-white border-2 border-white shadow-md pointer-events-none -translate-x-1/2"
            style={{
              left: `${(hsv.h / 360) * 100}%`,
              backgroundColor: pureHueCss,
            }}
          />
        </div>
      </div>

      {/* HEX / RGB Value Controls */}
      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={() => setHexMode((m) => !m)}
          className="flex items-center gap-1 h-8 px-2 rounded-md border border-line-subtle bg-field text-[12px] font-medium text-ink hover:bg-panel-hi cursor-pointer shrink-0"
        >
          <span>{hexMode ? 'HEX' : 'RGB'}</span>
          <Icon name="chev-down" size={12} className="text-muted" />
        </button>

        {hexMode ? (
          <input
            type="text"
            value={hexInput}
            aria-label="HEX color value"
            onFocus={() => setHexFocused(true)}
            onChange={(e) => {
              setHexInput(e.target.value);
              const parsed = hexToRgb(e.target.value);
              if (parsed) {
                lastCommittedRef.current = parsed;
                setHsv(rgbToHsv(parsed));
                onChange(parsed);
              }
            }}
            onBlur={() => {
              setHexFocused(false);
              commitHex(hexInput);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                commitHex(hexInput);
                e.currentTarget.blur();
              }
            }}
            className="flex-1 min-w-0 h-8 px-2.5 rounded-md border border-line bg-field font-mono text-[12.5px] text-ink focus:border-accent focus:outline-none"
          />
        ) : (
          <div className="flex flex-1 min-w-0 gap-1.5">
            {(['r', 'g', 'b'] as const).map((ch) => (
              <label
                key={ch}
                className="flex flex-1 min-w-0 items-center justify-between h-8 px-2 rounded-md border border-line bg-field focus-within:border-accent"
              >
                <span className="text-[11px] font-semibold uppercase text-muted mr-1">
                  {ch}
                </span>
                <input
                  type="number"
                  min={0}
                  max={255}
                  value={color[ch]}
                  onChange={(e) => handleChannelChange(ch, e.target.value)}
                  className="w-10 bg-transparent text-right font-mono text-[12px] text-ink focus:outline-none [appearance:textfield]"
                />
              </label>
            ))}
          </div>
        )}
      </div>

      {/* 2x6 Quick Colours Swatches */}
      <div className="pt-1 flex flex-col gap-1.5">
        <CapsLabel>Quick colors</CapsLabel>
        <div className="grid grid-cols-6 gap-2">
          {STUDIO_SWATCHES.map((sw, idx) => {
            const active = rgbEqual(color, sw);
            const isBlack = sw.r === 0 && sw.g === 0 && sw.b === 0;
            const swHex = rgbToHex(sw);
            return (
              <button
                key={idx}
                type="button"
                title={swHex}
                aria-label={`Select swatch ${swHex}`}
                onClick={() => {
                  lastCommittedRef.current = sw;
                  setHsv(rgbToHsv(sw));
                  setHexInput(swHex);
                  onChange({ ...sw });
                }}
                className={`h-7 w-7 mx-auto rounded-full border-2 transition-transform hover:scale-110 cursor-pointer ${
                  active
                    ? 'border-accent ring-2 ring-accent/35'
                    : isBlack
                    ? 'border-[#45464E] hover:border-ink'
                    : 'border-transparent hover:border-ink'
                }`}
                style={{ backgroundColor: swHex }}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}
