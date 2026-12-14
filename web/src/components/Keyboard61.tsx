import { memo, useEffect, useRef, useState } from 'react';
import { KEYS_61, KEYBOARD_GEOMETRY, type Key61 } from '@/layout/keys61';
import { defaultMainKeycode, formatKeycode } from '@/data/keycodes';
import {
  BOARD_FINISHES,
  hexToRgba,
  readableAccentOnWhite,
  type BoardFinishId,
} from '@/theme/tokens';

export type KeyboardOverlayMode =
  | 'telemetry'
  | 'actuation'
  | 'switches'
  | 'lighting'
  | 'remap'
  | 'advanced'
  | 'gamepad';

export interface KeyVisualMeta {
  /** Actuation point in millimetres (e.g. 0.40). */
  actuationMm?: number;
  /** Rapid trigger press sensitivity in mm (0 or undefined = RT off). */
  rtDownMm?: number;
  /** Rapid trigger release sensitivity in mm. */
  rtUpMm?: number;
  /** Continuous Rapid Trigger enabled. */
  continuousRt?: boolean;
  /** Optional bottom-right badge ("SOCD", "RS", "DKS", "MT", "TGL", "MAC", "A", "LT"). */
  advBadge?: string;
  /** Optional explicit top-left corner readout (overrides default actuation/depth corner). */
  cornerLabel?: string;
  /** Optional explicit center keycap legend (overrides default ANSI `shortLabel`). */
  centerLabel?: string;
  /** Render legend dimmed (e.g. transparent `▽` key on Fn layer or RT disabled). */
  dimmed?: boolean;
  /** Highlight keycap with accent tint (e.g. paired key, bound slot, active layer key). */
  highlighted?: boolean;
  /** Optional custom overlay tint colour (CSS hex/rgba). */
  tintColor?: string;
  /** Calibration state overlay on Switches & Cal view. */
  calibrationState?: 'pending' | 'done' | 'flagged';
  /** Optional per-key RGB colour `[r, g, b]` for underglow / lighting studio preview. */
  rgb?: readonly [number, number, number];
}

export interface KeyClickModifiers {
  shiftKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
}

export interface Keyboard61Props {
  /** Overlay mode controlling how legends, badges, and RGB glow render. */
  mode?: KeyboardOverlayMode;
  /** Board chassis & keycap finish (`'black'` or `'white'`). */
  finish: BoardFinishId;
  /** Active studio accent hex (e.g. `#F3D660`). */
  accentHex: string;
  /** Live 61-key press depths in millimetres (`0.00` .. `4.00`), indexed `0..60`. */
  depthsMm?: readonly number[];
  /** Maximum switch travel in mm (defaults to `4.0`). */
  maxTravelMm?: number;
  /** Optional per-key physical travel in mm (`3.4` / `3.5` / `4.0`), indexed `0..60`. */
  perKeyTravelMm?: readonly number[];
  /** Optional per-key metadata, indexed `0..60`. */
  keyMeta?: readonly (KeyVisualMeta | undefined)[];
  /** Optional active Layer-0 keymap (61 keycodes) so remapped keys display their live legend across all views. */
  layer0Keymap?: readonly number[];
  /** Multi-select set of selected key indices (`0..60`). Takes precedence over `selectedKeyIndex`. */
  selectedKeys?: ReadonlySet<number>;
  /** Single-select fallback key index (`0..60`) or `null`. */
  selectedKeyIndex?: number | null;
  /** Unsaved draft dirty key indices (`0..60`) shown with a crisp yellow/accent corner dot. */
  dirtyKeys?: ReadonlySet<number>;
  /** Rich click handler with Shift/Ctrl/Meta modifiers for multi-select. */
  onKeyClick?: (keyIndex: number, modifiers: KeyClickModifiers) => void;
  /** Optional click-and-drag brush select callback (sweeps keys to selected/deselected while dragging). */
  onKeyDragSelect?: (keyIndex: number, selected: boolean) => void;
  /** Simple single-key select handler (backward compatible). */
  onSelectKey?: (keyIndex: number) => void;
  /** Optional drag-and-drop target callback (e.g. drop keycode/gamepad button onto keycap). */
  onKeyDrop?: (keyIndex: number, dataTransfer: DataTransfer) => void;
  /** Optional press/release callbacks for interactive Demo Mode mouse-hold testing. */
  onKeyPressStart?: (keyIndex: number) => void;
  onKeyPressEnd?: (keyIndex: number) => void;
  /** Fast 61-entry RGB array `[r, g, b]` for animated Lighting preview (overrides `keyMeta[i].rgb`). */
  rgbColors?: readonly (readonly [number, number, number])[];
  /** LED brightness factor `0..1` for key glow (defaults to `0.35`, or `1.0` in `lighting` mode). */
  rgbBrightness?: number;
}

const TEAL_CRT = '#14B8A6';

function keycapFontSize(label: string, width: number, custom: boolean): number {
  if (custom && label.length >= 6 && width <= 1.25) return 9.2;
  if (label.length >= 6 && width <= 1.25) return 9.5;
  if (label.length >= 4 && width <= 1.0) return 10.5;
  return 12.5;
}

function glowNormalize(c: readonly [number, number, number]): [number, number, number] {
  const m = Math.max(c[0], c[1], c[2]);
  if (m < 1) return [0, 0, 0];
  const k = 255 / m;
  return [
    Math.min(255, Math.round(c[0] * k)),
    Math.min(255, Math.round(c[1] * k)),
    Math.min(255, Math.round(c[2] * k)),
  ];
}

export const Keyboard61 = memo(function Keyboard61({
  mode = 'telemetry',
  finish,
  accentHex,
  depthsMm,
  maxTravelMm = 4.0,
  perKeyTravelMm,
  keyMeta,
  layer0Keymap,
  selectedKeys,
  selectedKeyIndex = null,
  dirtyKeys,
  onKeyClick,
  onKeyDragSelect,
  onSelectKey,
  onKeyDrop,
  onKeyPressStart,
  onKeyPressEnd,
  rgbColors,
  rgbBrightness,
}: Keyboard61Props) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [containerWidth, setContainerWidth] = useState<number>(KEYBOARD_GEOMETRY.caseW);
  const [hoveredKey, setHoveredKey] = useState<number | null>(null);
  const [dragHoverKey, setDragHoverKey] = useState<number | null>(null);
  const dragBrushModeRef = useRef<boolean | null>(null);

  useEffect(() => {
    const endBrush = () => {
      dragBrushModeRef.current = null;
    };
    window.addEventListener('mouseup', endBrush);
    window.addEventListener('blur', endBrush);
    return () => {
      window.removeEventListener('mouseup', endBrush);
      window.removeEventListener('blur', endBrush);
    };
  }, []);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => {
      const w = el.clientWidth;
      if (w > 0) setContainerWidth(Math.min(w, KEYBOARD_GEOMETRY.caseW));
    };
    update();
    if (typeof ResizeObserver !== 'undefined') {
      const ro = new ResizeObserver(update);
      ro.observe(el);
      return () => ro.disconnect();
    }
    window.addEventListener('resize', update);
    return () => window.removeEventListener('resize', update);
  }, []);

  const look = BOARD_FINISHES[finish];
  const isWhite = finish === 'white';
  const isLighting = mode === 'lighting';
  const effectiveBright = rgbBrightness ?? (isLighting ? 1.0 : 0.35);
  const s = Math.max(0.28, Math.min(1.0, containerWidth / KEYBOARD_GEOMETRY.caseW));
  const showKeyOverlays = s >= 0.72;

  const unit = KEYBOARD_GEOMETRY.unit * s;
  const x0 = KEYBOARD_GEOMETRY.x0 * s;
  const y0 = KEYBOARD_GEOMETRY.y0 * s;
  const gap = KEYBOARD_GEOMETRY.gap * s;
  const caseW = KEYBOARD_GEOMETRY.caseW * s;
  const caseH = KEYBOARD_GEOMETRY.caseH * s;
  const lip = KEYBOARD_GEOMETRY.lip * s;
  const earX = Math.round(KEYBOARD_GEOMETRY.earX * s);
  const earH = Math.round(KEYBOARD_GEOMETRY.earH * s);

  const effectiveAccent = isWhite ? readableAccentOnWhite(accentHex) : accentHex;
  const effectiveTeal = isWhite ? readableAccentOnWhite(TEAL_CRT) : '#2DD4BF';
  const plateBg =
    isLighting && effectiveBright > 0.02 ? look.plateLighting : look.plate;
  const plateEdge =
    isLighting && effectiveBright > 0.02 ? look.plateLightingEdge : look.plateEdge;

  return (
    <div ref={containerRef} className="w-full max-w-full overflow-x-auto select-none">
      <div
        className="relative mx-auto shrink-0"
        style={{ width: `${caseW}px`, height: `${caseH}px` }}
        role="group"
        aria-label="MAD60 HE V2 61-key interactive Hall-effect keyboard"
      >
        {/* Grounded shadow cast by upper-left USB-C ear */}
        <div
          className="absolute"
          style={{
            left: 0,
            top: 0,
            width: `${earX + 4}px`,
            height: `${earH}px`,
            borderTopLeftRadius: `${16 * s}px`,
            borderBottomLeftRadius: `${12 * s}px`,
            backgroundColor: look.case,
            boxShadow: '0 10px 20px rgba(0,0,0,0.28), 0 2px 5px rgba(0,0,0,0.30)',
          }}
        />

        {/* Main machined chassis */}
        <div
          className="absolute"
          style={{
            left: `${earX}px`,
            top: 0,
            width: `${caseW - earX}px`,
            height: `${caseH}px`,
            borderTopRightRadius: `${16 * s}px`,
            borderBottomRightRadius: `${16 * s}px`,
            borderBottomLeftRadius: `${16 * s}px`,
            background: isWhite
              ? `linear-gradient(180deg, #F5F7FA 0%, ${look.case} 100%)`
              : `linear-gradient(180deg, #232730 0%, ${look.case} 100%)`,
            border: `1px solid ${look.caseEdge}`,
            boxShadow: isWhite
              ? 'inset 0 1px 0 rgba(255,255,255,0.88), 0 18px 42px rgba(0,0,0,0.48), 0 4px 12px rgba(0,0,0,0.32)'
              : 'inset 0 1px 0 rgba(255,255,255,0.07), 0 20px 46px rgba(0,0,0,0.60), 0 4px 12px rgba(0,0,0,0.42)',
          }}
        />

        {/* Sculpted front lip */}
        <div
          className="absolute pointer-events-none"
          style={{
            left: `${earX + 1}px`,
            top: `${caseH - lip}px`,
            width: `${caseW - earX - 2}px`,
            height: `${lip - 1}px`,
            borderBottomLeftRadius: `${15 * s}px`,
            borderBottomRightRadius: `${15 * s}px`,
            background: isWhite
              ? `linear-gradient(180deg, ${look.lip} 0%, #D5DAE3 100%)`
              : `linear-gradient(180deg, ${look.lip} 0%, #12151A 100%)`,
            borderTop: `1px solid ${look.caseEdge}`,
            boxShadow: isWhite
              ? 'inset 0 1px 0 rgba(255,255,255,0.55)'
              : 'inset 0 1px 0 rgba(255,255,255,0.04)',
          }}
        />

        {/* Upper-left strap / USB-C ear */}
        <div
          className="absolute pointer-events-none"
          style={{
            left: 0,
            top: 0,
            width: `${earX + 1}px`,
            height: `${earH}px`,
            borderTopLeftRadius: `${16 * s}px`,
            borderBottomLeftRadius: `${12 * s}px`,
            backgroundColor: look.case,
            borderTop: `1px solid ${look.caseEdge}`,
            borderLeft: `1px solid ${look.caseEdge}`,
            borderBottom: `1px solid ${look.caseEdge}`,
            boxShadow: isWhite
              ? 'inset 0 1px 0 rgba(255,255,255,0.85)'
              : 'inset 0 1px 0 rgba(255,255,255,0.07)',
          }}
        />

        {/* 2px interior bridge over ear/chassis join */}
        <div
          className="absolute pointer-events-none"
          style={{
            left: `${earX}px`,
            top: '2px',
            width: '2px',
            height: `${Math.max(1, earH - 3)}px`,
            backgroundColor: look.case,
          }}
        />

        {/* Precision USB-C left cable notch */}
        <div
          className="absolute pointer-events-none"
          style={{
            left: `${6 * s}px`,
            top: `${16 * s}px`,
            width: `${12 * s}px`,
            height: `${92 * s}px`,
            borderRadius: '9999px',
            backgroundColor: look.notch,
            border: `1px solid ${look.caseEdge}`,
            boxShadow: 'inset 0 2px 4px rgba(0,0,0,0.45)',
          }}
        />

        {/* Recessed switch plate well */}
        <div
          className="absolute pointer-events-none"
          style={{
            left: `${x0 - 4 * s}px`,
            top: `${y0 - 4 * s}px`,
            width: `${15 * unit + 8 * s}px`,
            height: `${5 * unit + 8 * s}px`,
            borderRadius: `${6 * s}px`,
            backgroundColor: plateBg,
            border: `1px solid ${plateEdge}`,
            boxShadow: isWhite
              ? 'inset 0 2px 6px rgba(15,20,30,0.22)'
              : 'inset 0 3px 8px rgba(0,0,0,0.72)',
          }}
        />

        {/* 61 Physical Keycaps */}
        {KEYS_61.map((k: Key61) => {
          const left = x0 + k.x * unit + gap;
          const top = y0 + k.y * unit + gap;
          const width = k.width * unit - 2 * gap;
          const height = unit - 2 * gap;

          const meta = keyMeta?.[k.index];
          const travel = perKeyTravelMm?.[k.index] ?? maxTravelMm;
          const depthMm = Math.max(0, Math.min(travel, depthsMm?.[k.index] ?? 0));
          const pressFrac = travel > 0 ? Math.min(1, depthMm / travel) : 0;
          const isPressed = depthMm > 0.04;
          const isActuated =
            meta?.actuationMm !== undefined
              ? depthMm >= meta.actuationMm && isPressed
              : depthMm >= 0.4;

          const isSelected = selectedKeys
            ? selectedKeys.has(k.index)
            : selectedKeyIndex === k.index;
          const isDirty = dirtyKeys?.has(k.index) ?? false;
          const isHovered = hoveredKey === k.index;
          const isDropTarget = dragHoverKey === k.index;

          const hasRt = !isLighting && (meta?.rtDownMm ?? 0) > 0;
          const isCrt = Boolean(hasRt && meta?.continuousRt);

          const rgb = rgbColors?.[k.index] ?? meta?.rgb;
          const rgbMax = rgb ? Math.max(rgb[0], rgb[1], rgb[2]) : 0;
          const hasGlow = Boolean(rgb && effectiveBright > 0.02 && rgbMax > 0);
          const normGlow = hasGlow && rgb ? glowNormalize(rgb) : null;
          const kInt = hasGlow ? Math.pow(rgbMax / 255, 0.55) : 0;

          const glowShadow =
            normGlow && isLighting
              ? `0 ${Math.max(1, Math.round(2 * s))}px ${Math.round(12 * s)}px rgba(${normGlow[0]}, ${normGlow[1]}, ${normGlow[2]}, ${(
                  (0.42 + 0.44 * effectiveBright) *
                  kInt
                ).toFixed(2)}), 0 1px ${Math.round(4 * s)}px rgba(${normGlow[0]}, ${normGlow[1]}, ${normGlow[2]}, ${(
                  (0.48 + 0.35 * effectiveBright) *
                  kInt
                ).toFixed(2)})`
              : normGlow
              ? `0 ${Math.max(1, Math.round(2 * s))}px ${Math.round(8 * s)}px rgba(${normGlow[0]}, ${normGlow[1]}, ${normGlow[2]}, ${(
                  0.32 *
                  effectiveBright *
                  kInt
                ).toFixed(2)}), 0 2px 3px rgba(0,0,0,0.38)`
              : isWhite
              ? '0 2px 3px rgba(15,20,30,0.18)'
              : '0 2px 4px rgba(0,0,0,0.48)';

          // Legend colour in Lighting mode takes on the lit LED colour (matching keyboard.rs)
          let legendColor = look.legend;
          if (isLighting && normGlow) {
            const lum =
              (0.299 * normGlow[0] + 0.587 * normGlow[1] + 0.114 * normGlow[2]) / 255;
            if (isWhite && lum > 0.52) {
              const scale = 0.46 / lum;
              legendColor = `rgba(${Math.round(normGlow[0] * scale)}, ${Math.round(
                normGlow[1] * scale,
              )}, ${Math.round(normGlow[2] * scale)}, ${(
                0.72 +
                0.28 * effectiveBright
              ).toFixed(2)})`;
            } else {
              legendColor = `rgba(${normGlow[0]}, ${normGlow[1]}, ${normGlow[2]}, ${(
                0.55 +
                0.45 * effectiveBright
              ).toFixed(2)})`;
            }
          } else if (meta?.dimmed) {
            legendColor = isWhite
              ? 'rgba(27,30,38,0.55)'
              : 'rgba(232,236,244,0.55)';
          } else if (isLighting && !normGlow) {
            legendColor = isWhite
              ? 'rgba(27,30,38,0.38)'
              : 'rgba(232,236,244,0.38)';
          }

          const rtBarColor =
            hasRt && (mode === 'telemetry' || mode === 'actuation')
              ? isCrt
                ? TEAL_CRT
                : accentHex
              : mode === 'remap' && meta?.highlighted
              ? accentHex
              : undefined;

          const borderColor = isDropTarget
            ? '#4ADE80'
            : isSelected
            ? effectiveAccent
            : isHovered
            ? look.hoverBorder
            : 'transparent';

          const pressOverlayAlpha =
            !isLighting && isPressed
              ? isWhite
                ? 0.16 + 0.42 * pressFrac
                : 0.16 + 0.34 * pressFrac
              : 0;
          const rtTintAlpha =
            hasRt && (mode === 'telemetry' || mode === 'actuation')
              ? isWhite
                ? 0.13
                : 0.18
              : 0;
          const hlTintAlpha =
            !isLighting && meta?.highlighted ? (isWhite ? 0.15 : 0.22) : 0;
          const selTintAlpha = isSelected ? (isWhite ? 0.24 : 0.18) : 0;

          let calOverlay: string | undefined;
          if (meta?.calibrationState === 'done') {
            calOverlay = 'rgba(74, 222, 128, 0.38)';
          } else if (meta?.calibrationState === 'pending') {
            calOverlay = 'rgba(245, 184, 65, 0.42)';
          } else if (meta?.calibrationState === 'flagged') {
            calOverlay = 'rgba(245, 184, 65, 0.24)';
          }

          const cornerText =
            meta?.cornerLabel !== undefined
              ? meta.cornerLabel
              : isLighting
              ? undefined
              : isPressed
              ? depthMm.toFixed(2)
              : meta?.actuationMm !== undefined
              ? meta.actuationMm.toFixed(2)
              : undefined;
          const visibleCornerText = showKeyOverlays ? cornerText : undefined;
          const showAdvBadge = Boolean(showKeyOverlays && meta?.advBadge && !isLighting);

          const rawTint = meta?.tintColor?.trim();
          const resolvedTintColor = rawTint
            ? /^#[0-9a-fA-F]{6}$/.test(rawTint)
              ? hexToRgba(rawTint, 0.22)
              : /^#[0-9a-fA-F]{3}$/.test(rawTint)
              ? hexToRgba(
                  `#${rawTint[1]}${rawTint[1]}${rawTint[2]}${rawTint[2]}${rawTint[3]}${rawTint[3]}`,
                  0.22,
                )
              : rawTint
            : undefined;

          const cornerColor = isPressed
            ? effectiveAccent
            : hasRt
            ? isCrt
              ? effectiveTeal
              : effectiveAccent
            : isSelected
            ? effectiveAccent
            : isWhite
            ? 'rgba(27,30,38,0.78)'
            : 'rgba(232,236,244,0.78)';

          let centerText = k.shortLabel;
          let isCustomCenter = false;
          if (meta?.centerLabel !== undefined) {
            centerText = meta.centerLabel;
            isCustomCenter = meta.centerLabel !== k.shortLabel;
          } else if (layer0Keymap) {
            const code = layer0Keymap[k.index];
            if (
              code !== undefined &&
              code !== 0x00 &&
              code !== 0x01 &&
              code !== defaultMainKeycode(k.index)
            ) {
              centerText = formatKeycode(code, { compact: true });
              isCustomCenter = true;
            }
          }
          const mainFs = keycapFontSize(centerText, k.width, isCustomCenter) * s;
          const capRadius = Math.max(3, 5 * s);
          const pressSink = isPressed ? Math.min(2.2 * s, pressFrac * 2.5 * s) : 0;

          return (
            <button
              key={k.index}
              type="button"
              aria-pressed={isSelected}
              aria-label={`${k.label}: depth ${depthMm.toFixed(2)} mm${
                meta?.actuationMm !== undefined
                  ? `, actuation ${meta.actuationMm.toFixed(2)} mm`
                  : ''
              }${meta?.advBadge ? `, ${meta.advBadge}` : ''}`}
              title={`${k.label} (R${k.row}C${k.col}) · ${depthMm.toFixed(2)} mm${
                meta?.actuationMm !== undefined
                  ? ` · Act ${meta.actuationMm.toFixed(2)} mm`
                  : ''
              }${meta?.advBadge ? ` · ${meta.advBadge}` : ''}`}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  if (onKeyClick) {
                    onKeyClick(k.index, {
                      shiftKey: e.shiftKey,
                      ctrlKey: e.ctrlKey,
                      metaKey: e.metaKey,
                    });
                  } else {
                    onSelectKey?.(k.index);
                  }
                }
              }}
              onMouseEnter={() => {
                setHoveredKey(k.index);
                if (dragBrushModeRef.current !== null && onKeyDragSelect) {
                  onKeyDragSelect(k.index, dragBrushModeRef.current);
                }
              }}
              onMouseLeave={() => {
                setHoveredKey((prev) => (prev === k.index ? null : prev));
                onKeyPressEnd?.(k.index);
              }}
              onMouseDown={(e) => {
                e.preventDefault();
                if (e.button === 0 && !e.shiftKey && onKeyDragSelect) {
                  dragBrushModeRef.current = !isSelected;
                }
                if (onKeyClick) {
                  onKeyClick(k.index, {
                    shiftKey: e.shiftKey,
                    ctrlKey: e.ctrlKey,
                    metaKey: e.metaKey,
                  });
                } else {
                  onSelectKey?.(k.index);
                }
                onKeyPressStart?.(k.index);
              }}
              onMouseUp={() => {
                dragBrushModeRef.current = null;
                onKeyPressEnd?.(k.index);
              }}
              onDragOver={
                onKeyDrop
                  ? (e) => {
                      e.preventDefault();
                      setDragHoverKey(k.index);
                    }
                  : undefined
              }
              onDragLeave={
                onKeyDrop
                  ? () => {
                      setDragHoverKey((prev) => (prev === k.index ? null : prev));
                    }
                  : undefined
              }
              onDrop={
                onKeyDrop
                  ? (e) => {
                      e.preventDefault();
                      setDragHoverKey(null);
                      onKeyDrop(k.index, e.dataTransfer);
                    }
                  : undefined
              }
              className="absolute cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 focus-visible:ring-offset-[#0D0F13] focus-visible:z-30"
              style={{
                left: `${left}px`,
                top: `${top}px`,
                width: `${width}px`,
                height: `${height}px`,
                borderRadius: `${Math.max(4, 6 * s)}px`,
                backgroundColor: look.keySide,
                border: `2px solid ${borderColor}`,
                boxShadow: glowShadow,
                padding: 0,
              }}
            >
              {/* Keycap top sculpted dish */}
              <div
                className="absolute overflow-hidden flex items-center justify-center transition-transform duration-75"
                style={{
                  left: `${Math.max(1, 2 * s)}px`,
                  right: `${Math.max(1, 2 * s)}px`,
                  top: `${Math.max(0.5, 1 * s) + pressSink}px`,
                  bottom: `${Math.max(2, 5 * s - pressSink)}px`,
                  borderRadius: `${capRadius}px`,
                  background: isWhite
                    ? `linear-gradient(180deg, #FFFFFF 0%, ${look.key} 55%, #EFF2F7 100%)`
                    : `linear-gradient(180deg, #2D333E 0%, ${look.key} 52%, #20252E 100%)`,
                  border: `1px solid ${look.capBorder}`,
                  boxShadow: isWhite
                    ? 'inset 0 1px 0 rgba(255,255,255,0.9), inset 0 -1px 1px rgba(15,20,30,0.08)'
                    : 'inset 0 1px 0 rgba(255,255,255,0.08), inset 0 -1px 2px rgba(0,0,0,0.38)',
                  color: legendColor,
                }}
              >
                {/* Custom tint overlay (e.g. switch travel colour) */}
                {resolvedTintColor && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{ backgroundColor: resolvedTintColor }}
                  />
                )}

                {/* Calibration state overlay */}
                {calOverlay && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{ backgroundColor: calOverlay }}
                  />
                )}

                {/* Subtle RT background tint */}
                {rtTintAlpha > 0 && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{
                      backgroundColor: hexToRgba(
                        isCrt ? TEAL_CRT : accentHex,
                        rtTintAlpha,
                      ),
                    }}
                  />
                )}

                {/* Mode highlight tint (Advanced/Remap/Gamepad) */}
                {hlTintAlpha > 0 && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{ backgroundColor: hexToRgba(accentHex, hlTintAlpha) }}
                  />
                )}

                {/* Selected tint */}
                {selTintAlpha > 0 && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{ backgroundColor: hexToRgba(accentHex, selTintAlpha) }}
                  />
                )}

                {/* Drag drop hover tint */}
                {isDropTarget && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{ backgroundColor: 'rgba(74, 222, 128, 0.30)' }}
                  />
                )}

                {/* Live press depth tint */}
                {pressOverlayAlpha > 0 && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{
                      backgroundColor: hexToRgba(
                        isActuated ? accentHex : '#94A3B8',
                        pressOverlayAlpha,
                      ),
                    }}
                  />
                )}

                {/* Top bevel glint (when no RT bar) */}
                {!rtBarColor && (
                  <div
                    className="absolute inset-0 pointer-events-none"
                    style={{
                      borderRadius: `${Math.max(2, capRadius - 1)}px`,
                      borderTop: `1px solid ${look.capTopGlint}`,
                    }}
                  />
                )}

                {/* Rapid Trigger / Remap top bar */}
                {rtBarColor && (
                  <div
                    className="absolute top-0 left-0 right-0 pointer-events-none"
                    style={{
                      height: `${Math.max(2, 2.5 * s)}px`,
                      backgroundColor: rtBarColor,
                    }}
                  />
                )}

                {/* Main legend */}
                <span
                  className={`relative z-10 leading-none truncate px-0.5 ${
                    isLighting || isCustomCenter ? 'font-semibold' : 'font-medium'
                  }`}
                  style={{
                    fontSize: `${mainFs}px`,
                    paddingTop: visibleCornerText ? `${4.5 * s}px` : 0,
                  }}
                >
                  {centerText}
                </span>

                {/* Bottom-right badge (SOCD / RS / DKS / MT / TGL / MAC / Gamepad) */}
                {showAdvBadge && meta?.advBadge && (
                  <span
                    className="absolute z-10 font-mono font-bold leading-none pointer-events-none"
                    style={{
                      bottom: `${3.5 * s}px`,
                      right: `${3 * s}px`,
                      padding: `${0.5 * s}px ${2.5 * s}px`,
                      borderRadius: `${Math.max(2, 2.5 * s)}px`,
                      fontSize: `${Math.max(6.5, 7.5 * s)}px`,
                      color: effectiveAccent,
                      backgroundColor: isWhite
                        ? isPressed
                          ? 'rgba(255,255,255,0.88)'
                          : 'rgba(27,30,38,0.08)'
                        : 'rgba(13,15,19,0.75)',
                    }}
                  >
                    {meta.advBadge}
                  </span>
                )}

                {/* Live press-depth progress bar along bottom edge */}
                {!isLighting && isPressed && (
                  <div
                    className="absolute bottom-0 left-0 right-0 pointer-events-none"
                    style={{
                      height: `${Math.max(2.5, 3 * s)}px`,
                      backgroundColor: isWhite
                        ? 'rgba(0,0,0,0.08)'
                        : 'rgba(0,0,0,0.45)',
                    }}
                  >
                    <div
                      className="h-full"
                      style={{
                        width: `${(pressFrac * 100).toFixed(1)}%`,
                        backgroundColor: isActuated ? effectiveAccent : '#94A3B8',
                      }}
                    />
                  </div>
                )}
              </div>

              {/* Top-left corner readout */}
              {visibleCornerText && (
                <span
                  className={`absolute z-20 font-mono leading-none pointer-events-none tabular-nums ${
                    isPressed || hasRt ? 'font-bold' : 'font-normal'
                  }`}
                  style={{
                    top: `${1 + 4 * s}px`,
                    left: `${1 + 4 * s}px`,
                    fontSize: `${Math.max(7.5, 8.75 * s)}px`,
                    color: cornerColor,
                  }}
                >
                  {visibleCornerText}
                </span>
              )}

              {/* Yellow / Accent dirty dot for unsaved draft changes */}
              {isDirty && (
                <span
                  className="absolute z-20 rounded-full pointer-events-none"
                  title="Unsaved change"
                  style={{
                    top: `${Math.max(2, 3.5 * s)}px`,
                    right: `${Math.max(2, 3.5 * s)}px`,
                    width: `${Math.max(4.5, 5.5 * s)}px`,
                    height: `${Math.max(4.5, 5.5 * s)}px`,
                    backgroundColor: effectiveAccent,
                    boxShadow: '0 0 0 1px rgba(13,15,19,0.75)',
                  }}
                />
              )}
            </button>
          );
        })}
      </div>
    </div>
  );
});
