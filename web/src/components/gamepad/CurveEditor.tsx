import { useCallback, useRef, useState } from 'react';
import { CapsLabel, StatusPill } from '@/components/ui';

export type AnalogCurvePoint = [number, number];
export type AnalogCurve = [
  AnalogCurvePoint,
  AnalogCurvePoint,
  AnalogCurvePoint,
  AnalogCurvePoint,
];

export interface AnalogCurvePreset {
  readonly id: string;
  readonly label: string;
  readonly description: string;
  readonly curve: AnalogCurve;
}

/** Curated 4-point analog response curve presets (strictly monotonic X in 0..255). */
export const ANALOG_CURVE_PRESETS: readonly AnalogCurvePreset[] = [
  {
    id: 'linear',
    label: 'Linear',
    description: '1:1 travel-to-stick mapping with small top deadzone.',
    curve: [
      [10, 0],
      [90, 85],
      [170, 170],
      [245, 255],
    ],
  },
  {
    id: 'fps',
    label: 'Aggressive FPS',
    description: 'Fast ramp for snappy strafing and immediate sprint speed.',
    curve: [
      [8, 0],
      [60, 145],
      [135, 225],
      [220, 255],
    ],
  },
  {
    id: 'racing',
    label: 'Smooth Racing',
    description: 'Fine low-end precision for gentle throttle and steering.',
    curve: [
      [14, 0],
      [105, 45],
      [190, 140],
      [248, 255],
    ],
  },
  {
    id: 'scurve',
    label: 'S-Curve',
    description: 'Soft start and soft top-out with brisk mid-stroke transition.',
    curve: [
      [16, 0],
      [92, 48],
      [164, 208],
      [242, 255],
    ],
  },
];

/** Exact piecewise-linear 4-point curve evaluation matching `libhmk_ui.rs`. */
export function evalAnalogCurve(raw: number, curve: AnalogCurve): number {
  const x = Math.max(0, Math.min(255, raw));
  if (x <= curve[0][0]) {
    return Math.max(0, Math.min(1, curve[0][1] / 255));
  }
  if (x >= curve[3][0]) {
    return Math.max(0, Math.min(1, curve[3][1] / 255));
  }
  for (let i = 0; i < 3; i++) {
    const [x0, y0] = curve[i];
    const [x1, y1] = curve[i + 1];
    if (x <= x1) {
      const span = Math.max(1, x1 - x0);
      const t = Math.max(0, Math.min(1, (x - x0) / span));
      const y = y0 + (y1 - y0) * t;
      return Math.max(0, Math.min(1, y / 255));
    }
  }
  return Math.max(0, Math.min(1, curve[3][1] / 255));
}

export function curvesEqual(a: AnalogCurve, b: AnalogCurve): boolean {
  for (let i = 0; i < 4; i++) {
    if (a[i][0] !== b[i][0] || a[i][1] !== b[i][1]) return false;
  }
  return true;
}

export function cloneCurve(c: AnalogCurve): AnalogCurve {
  return [
    [c[0][0], c[0][1]],
    [c[1][0], c[1][1]],
    [c[2][0], c[2][1]],
    [c[3][0], c[3][1]],
  ];
}

const SVG_W = 420;
const SVG_H = 196;
const PAD_L = 38;
const PAD_R = 14;
const PAD_T = 14;
const PAD_B = 26;
const PLOT_W = SVG_W - PAD_L - PAD_R;
const PLOT_H = SVG_H - PAD_T - PAD_B;
const MIN_X_GAP = 5;

function toSvgX(rawX: number): number {
  return PAD_L + (Math.max(0, Math.min(255, rawX)) / 255) * PLOT_W;
}

function toSvgY(rawY: number): number {
  return PAD_T + (1 - Math.max(0, Math.min(255, rawY)) / 255) * PLOT_H;
}

export interface CurveEditorProps {
  curve: AnalogCurve;
  onChange: (next: AnalogCurve) => void;
  /** Live 0..255 press depth of the deepest active analog-bound key. */
  liveInputRaw?: number;
  disabled?: boolean;
}

export function CurveEditor({
  curve,
  onChange,
  liveInputRaw = 0,
  disabled = false,
}: CurveEditorProps) {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [selectedPt, setSelectedPt] = useState<number>(1);
  const [draggingPt, setDraggingPt] = useState<number | null>(null);
  const [focusedPt, setFocusedPt] = useState<number | null>(null);

  const clampPoint = useCallback(
    (ptIdx: number, rawX: number, rawY: number): [number, number] => {
      const minX = ptIdx === 0 ? 0 : curve[ptIdx - 1][0] + MIN_X_GAP;
      const maxX = ptIdx === 3 ? 255 : curve[ptIdx + 1][0] - MIN_X_GAP;
      const cx = Math.round(Math.max(minX, Math.min(maxX, rawX)));
      const cy = Math.round(Math.max(0, Math.min(255, rawY)));
      return [cx, cy];
    },
    [curve],
  );

  const updatePointFromClient = useCallback(
    (ptIdx: number, clientX: number, clientY: number) => {
      const svg = svgRef.current;
      if (!svg) return;
      const rect = svg.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;

      const svgX = ((clientX - rect.left) / rect.width) * SVG_W;
      const svgY = ((clientY - rect.top) / rect.height) * SVG_H;

      const rawX = ((svgX - PAD_L) / PLOT_W) * 255;
      const rawY = (1 - (svgY - PAD_T) / PLOT_H) * 255;
      const [nx, ny] = clampPoint(ptIdx, rawX, rawY);

      if (nx === curve[ptIdx][0] && ny === curve[ptIdx][1]) return;
      const next = cloneCurve(curve);
      next[ptIdx] = [nx, ny];
      onChange(next);
    },
    [clampPoint, curve, onChange],
  );

  const stepPointFor = useCallback(
    (ptIdx: number, dx: number, dy: number) => {
      if (disabled) return;
      const cur = curve[ptIdx];
      const [nx, ny] = clampPoint(ptIdx, cur[0] + dx, cur[1] + dy);
      if (nx === cur[0] && ny === cur[1]) return;
      const next = cloneCurve(curve);
      next[ptIdx] = [nx, ny];
      onChange(next);
    },
    [clampPoint, curve, disabled, onChange],
  );

  const stepPoint = useCallback(
    (axis: 0 | 1, delta: number) => {
      stepPointFor(selectedPt, axis === 0 ? delta : 0, axis === 1 ? delta : 0);
    },
    [selectedPt, stepPointFor],
  );

  // Build polyline path spanning x=0..255 so flat top/bottom clamps are shown accurately
  const pathPoints: Array<[number, number]> = [
    [0, curve[0][1]],
    curve[0],
    curve[1],
    curve[2],
    curve[3],
    [255, curve[3][1]],
  ];

  const lineD = pathPoints
    .map(([x, y], i) => `${i === 0 ? 'M' : 'L'} ${toSvgX(x).toFixed(1)} ${toSvgY(y).toFixed(1)}`)
    .join(' ');

  const areaD = `${lineD} L ${toSvgX(255).toFixed(1)} ${toSvgY(0).toFixed(1)} L ${toSvgX(0).toFixed(
    1,
  )} ${toSvgY(0).toFixed(1)} Z`;

  const hasLive = liveInputRaw > 4;
  const liveOutFrac = evalAnalogCurve(liveInputRaw, curve);
  const liveSvgX = toSvgX(liveInputRaw);
  const liveSvgY = toSvgY(liveOutFrac * 255);

  const selX = curve[selectedPt][0];
  const selY = curve[selectedPt][1];
  const minX = selectedPt === 0 ? 0 : curve[selectedPt - 1][0] + MIN_X_GAP;
  const maxX = selectedPt === 3 ? 255 : curve[selectedPt + 1][0] - MIN_X_GAP;

  return (
    <div className="flex flex-col gap-3">
      {/* Header + Presets */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1 rounded-lg border border-line-subtle bg-field p-1">
          {ANALOG_CURVE_PRESETS.map((preset) => {
            const active = curvesEqual(curve, preset.curve);
            return (
              <button
                key={preset.id}
                type="button"
                disabled={disabled}
                title={preset.description}
                onClick={() => onChange(cloneCurve(preset.curve))}
                className={`rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                  active
                    ? 'bg-accent text-on-accent font-semibold'
                    : 'text-muted hover:bg-panel-hi hover:text-ink'
                } ${disabled ? 'opacity-50 cursor-not-allowed' : 'cursor-pointer'}`}
              >
                {preset.label}
              </button>
            );
          })}
        </div>

        {hasLive ? (
          <StatusPill tone="accent" className="font-mono">
            In {Math.round((liveInputRaw / 255) * 100)}% · Out {Math.round(liveOutFrac * 100)}%
          </StatusPill>
        ) : (
          <span className="text-[11.5px] text-muted">
            Drag P1-P4 handles · Key travel to stick output
          </span>
        )}
      </div>

      {/* Interactive SVG Curve Plot */}
      <div className="rounded-lg border border-line bg-chrome p-1.5 select-none">
        <svg
          ref={svgRef}
          viewBox={`0 0 ${SVG_W} ${SVG_H}`}
          className="w-full h-auto block overflow-visible touch-none"
          role="img"
          aria-label="4-Point Analog Gamepad Response Curve"
        >
          <defs>
            <linearGradient id="gp-curve-fill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="var(--accent)" stopOpacity="0.34" />
              <stop offset="100%" stopColor="var(--accent)" stopOpacity="0.03" />
            </linearGradient>
          </defs>

          {/* Plot area background */}
          <rect
            x={PAD_L}
            y={PAD_T}
            width={PLOT_W}
            height={PLOT_H}
            rx={6}
            fill="#0E1116"
            stroke="#272D3A"
            strokeWidth={1}
          />

          {/* Grid lines (25%, 50%, 75%) */}
          {[0.25, 0.5, 0.75].map((frac) => {
            const gx = PAD_L + frac * PLOT_W;
            const gy = PAD_T + (1 - frac) * PLOT_H;
            const major = frac === 0.5;
            return (
              <g key={frac}>
                <line
                  x1={PAD_L}
                  y1={gy}
                  x2={PAD_L + PLOT_W}
                  y2={gy}
                  stroke={major ? '#272D3A' : '#1E232E'}
                  strokeWidth={1}
                />
                <line
                  x1={gx}
                  y1={PAD_T}
                  x2={gx}
                  y2={PAD_T + PLOT_H}
                  stroke={major ? '#272D3A' : '#1E232E'}
                  strokeWidth={1}
                />
              </g>
            );
          })}

          {/* Reference linear diagonal */}
          <line
            x1={toSvgX(0)}
            y1={toSvgY(0)}
            x2={toSvgX(255)}
            y2={toSvgY(255)}
            stroke="#2A3140"
            strokeWidth={1}
            strokeDasharray="4 4"
          />

          {/* Y axis labels */}
          <text x={PAD_L - 6} y={PAD_T + 4} textAnchor="end" fill="#949EAD" fontSize={9.5} className="font-mono">
            100%
          </text>
          <text
            x={PAD_L - 6}
            y={PAD_T + PLOT_H / 2 + 3}
            textAnchor="end"
            fill="#949EAD"
            fontSize={9.5}
            className="font-mono"
          >
            50%
          </text>
          <text
            x={PAD_L - 6}
            y={PAD_T + PLOT_H + 3}
            textAnchor="end"
            fill="#949EAD"
            fontSize={9.5}
            className="font-mono"
          >
            0%
          </text>

          {/* X axis labels */}
          <text x={PAD_L} y={SVG_H - 6} textAnchor="start" fill="#949EAD" fontSize={9.5} className="font-mono">
            0%
          </text>
          <text
            x={PAD_L + PLOT_W / 2}
            y={SVG_H - 6}
            textAnchor="middle"
            fill="#949EAD"
            fontSize={9.5}
            className="font-mono"
          >
            KEY TRAVEL DEPTH
          </text>
          <text
            x={PAD_L + PLOT_W}
            y={SVG_H - 6}
            textAnchor="end"
            fill="#949EAD"
            fontSize={9.5}
            className="font-mono"
          >
            100%
          </text>

          {/* Area fill & curve stroke */}
          <path d={areaD} fill="url(#gp-curve-fill)" />
          <path
            d={lineD}
            fill="none"
            stroke="var(--accent)"
            strokeWidth={2.4}
            strokeLinecap="round"
            strokeLinejoin="round"
          />

          {/* Live 60 Hz telemetry indicator along the curve */}
          {hasLive && (
            <g className="pointer-events-none">
              <line
                x1={liveSvgX}
                y1={PAD_T}
                x2={liveSvgX}
                y2={PAD_T + PLOT_H}
                stroke="#F2F4F8"
                strokeOpacity={0.35}
                strokeWidth={1.2}
                strokeDasharray="3 3"
              />
              <line
                x1={PAD_L}
                y1={liveSvgY}
                x2={liveSvgX}
                y2={liveSvgY}
                stroke="var(--accent)"
                strokeOpacity={0.45}
                strokeWidth={1.2}
                strokeDasharray="3 3"
              />
              <circle
                cx={liveSvgX}
                cy={liveSvgY}
                r={8.5}
                fill="var(--accent)"
                fillOpacity={0.22}
              />
              <circle
                cx={liveSvgX}
                cy={liveSvgY}
                r={4.2}
                fill="#F2F4F8"
                stroke="var(--accent)"
                strokeWidth={2}
              />
            </g>
          )}

          {/* 4 Draggable Control Points */}
          {curve.map(([px, py], idx) => {
            const cx = toSvgX(px);
            const cy = toSvgY(py);
            const active = selectedPt === idx;
            const dragging = draggingPt === idx;
            const focused = focusedPt === idx;
            const mmVal = ((px / 255) * 3.5).toFixed(2);
            const outPct = Math.round((py / 255) * 100);

            return (
              <g
                key={idx}
                tabIndex={disabled ? -1 : 0}
                role="slider"
                aria-label={`Curve point P${idx + 1}`}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={outPct}
                aria-valuetext={`${mmVal} mm to ${outPct}%`}
                className={`outline-none focus-visible:outline-none ${
                  disabled ? 'cursor-not-allowed' : 'cursor-grab active:cursor-grabbing'
                }`}
                onFocus={() => {
                  setFocusedPt(idx);
                  setSelectedPt(idx);
                }}
                onBlur={() => {
                  setFocusedPt((prev) => (prev === idx ? null : prev));
                }}
                onKeyDown={(e) => {
                  if (disabled) return;
                  const step = e.shiftKey ? 20 : 5;
                  if (e.key === 'ArrowLeft') {
                    e.preventDefault();
                    stepPointFor(idx, -step, 0);
                  } else if (e.key === 'ArrowRight') {
                    e.preventDefault();
                    stepPointFor(idx, step, 0);
                  } else if (e.key === 'ArrowUp') {
                    e.preventDefault();
                    stepPointFor(idx, 0, step);
                  } else if (e.key === 'ArrowDown') {
                    e.preventDefault();
                    stepPointFor(idx, 0, -step);
                  }
                }}
                onPointerDown={(e) => {
                  if (disabled) return;
                  e.preventDefault();
                  (e.currentTarget as SVGGElement).setPointerCapture(e.pointerId);
                  setSelectedPt(idx);
                  setDraggingPt(idx);
                  updatePointFromClient(idx, e.clientX, e.clientY);
                }}
                onPointerMove={(e) => {
                  if (disabled || draggingPt !== idx) return;
                  updatePointFromClient(idx, e.clientX, e.clientY);
                }}
                onPointerUp={(e) => {
                  if (draggingPt === idx) {
                    setDraggingPt(null);
                    try {
                      (e.currentTarget as SVGGElement).releasePointerCapture(e.pointerId);
                    } catch {
                      // ignore
                    }
                  }
                }}
                onPointerCancel={() => {
                  if (draggingPt === idx) setDraggingPt(null);
                }}
              >
                {/* Invisible hit target */}
                <circle cx={cx} cy={cy} r={14} fill="transparent" />
                {focused && (
                  <circle
                    cx={cx}
                    cy={cy}
                    r={12.5}
                    fill="none"
                    stroke="var(--accent)"
                    strokeWidth={2}
                    strokeDasharray="3 2"
                  />
                )}
                {(active || dragging) && (
                  <circle
                    cx={cx}
                    cy={cy}
                    r={dragging ? 12 : 10}
                    fill="var(--accent)"
                    fillOpacity={0.22}
                  />
                )}
                <circle
                  cx={cx}
                  cy={cy}
                  r={active ? 6.5 : 5.2}
                  fill={active ? '#F2F4F8' : 'var(--accent)'}
                  stroke={active ? 'var(--accent)' : '#11141A'}
                  strokeWidth={2}
                />
                <text
                  x={cx}
                  y={cy - 10}
                  textAnchor="middle"
                  fill={active ? '#F2F4F8' : '#949EAD'}
                  fontSize={9.5}
                  fontWeight={active ? 700 : 500}
                  className="font-mono pointer-events-none"
                >
                  P{idx + 1}
                </text>
              </g>
            );
          })}
        </svg>
      </div>

      {/* Point Selector & Fine Steppers */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line-subtle bg-field px-3 py-2">
        <div className="flex items-center gap-1 rounded-md border border-line-subtle bg-chrome p-0.5">
          {[0, 1, 2, 3].map((pi) => {
            const on = selectedPt === pi;
            return (
              <button
                key={pi}
                type="button"
                aria-pressed={on}
                onClick={() => setSelectedPt(pi)}
                className={`h-7 rounded-sm px-2.5 font-mono text-[11px] font-bold transition-colors cursor-pointer ${
                  on
                    ? 'bg-accent text-on-accent'
                    : 'text-muted hover:bg-panel-hi hover:text-ink'
                }`}
              >
                P{pi + 1}
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-4">
          <div className="flex items-center gap-1.5">
            <CapsLabel>Travel</CapsLabel>
            <button
              type="button"
              aria-label={`Decrease P${selectedPt + 1} travel depth`}
              disabled={disabled || selX <= minX}
              onClick={() => stepPoint(0, -8)}
              className="flex h-8 w-8 items-center justify-center rounded border border-line bg-panel text-[14px] font-bold text-ink hover:border-accent hover:bg-panel-hi disabled:opacity-40 cursor-pointer"
            >
              −
            </button>
            <span className="w-11 text-center font-mono text-[12px] font-semibold text-ink tabular-nums">
              {Math.round((selX / 255) * 100)}%
            </span>
            <button
              type="button"
              aria-label={`Increase P${selectedPt + 1} travel depth`}
              disabled={disabled || selX >= maxX}
              onClick={() => stepPoint(0, 8)}
              className="flex h-8 w-8 items-center justify-center rounded border border-line bg-panel text-[14px] font-bold text-ink hover:border-accent hover:bg-panel-hi disabled:opacity-40 cursor-pointer"
            >
              +
            </button>
          </div>

          <div className="flex items-center gap-1.5">
            <CapsLabel>Output</CapsLabel>
            <button
              type="button"
              aria-label={`Decrease P${selectedPt + 1} output`}
              disabled={disabled || selY <= 0}
              onClick={() => stepPoint(1, -8)}
              className="flex h-8 w-8 items-center justify-center rounded border border-line bg-panel text-[14px] font-bold text-ink hover:border-accent hover:bg-panel-hi disabled:opacity-40 cursor-pointer"
            >
              −
            </button>
            <span className="w-11 text-center font-mono text-[12px] font-semibold text-ink tabular-nums">
              {Math.round((selY / 255) * 100)}%
            </span>
            <button
              type="button"
              aria-label={`Increase P${selectedPt + 1} output`}
              disabled={disabled || selY >= 255}
              onClick={() => stepPoint(1, 8)}
              className="flex h-8 w-8 items-center justify-center rounded border border-line bg-panel text-[14px] font-bold text-ink hover:border-accent hover:bg-panel-hi disabled:opacity-40 cursor-pointer"
            >
              +
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
