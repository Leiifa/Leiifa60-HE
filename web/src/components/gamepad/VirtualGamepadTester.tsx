import { CapsLabel, StatusPill } from '@/components/ui';
import { evalAnalogCurve, type AnalogCurve } from './CurveEditor';

export interface LiveGamepadState {
  lx: number;
  ly: number;
  rx: number;
  ry: number;
  lt: number;
  rt: number;
  maxAnalogRaw: number;
  activeButtons: Set<number>;
}

/**
 * Computes live virtual Xbox stick vectors, analog triggers, and active digital
 * buttons from 61-key `0..255` press depth telemetry (matching `libhmk_ui.rs`).
 */
export function computeLiveGamepadState(
  rawDepths: readonly number[],
  gamepadButtons: readonly number[],
  options: {
    analogCurve: AnalogCurve;
    squareJoystick: boolean;
    snappyJoystick: boolean;
  },
): LiveGamepadState {
  const ls = [0, 0, 0, 0]; // up, down, left, right
  const rs = [0, 0, 0, 0];
  let lt = 0;
  let rt = 0;
  let maxAnalogRaw = 0;
  const activeButtons = new Set<number>();

  const len = Math.min(rawDepths.length, gamepadButtons.length);
  for (let i = 0; i < len; i++) {
    const bid = gamepadButtons[i] ?? 0;
    if (bid === 0) continue;
    const raw = Math.max(0, Math.min(255, rawDepths[i] ?? 0));

    if (bid >= 16 && bid <= 25) {
      if (raw > maxAnalogRaw) maxAnalogRaw = raw;
      const v = evalAnalogCurve(raw, options.analogCurve);
      if (bid >= 16 && bid <= 19) {
        const idx = bid - 16;
        if (v > ls[idx]) ls[idx] = v;
      } else if (bid >= 20 && bid <= 23) {
        const idx = bid - 20;
        if (v > rs[idx]) rs[idx] = v;
      } else if (bid === 24) {
        if (v > lt) lt = v;
      } else if (bid === 25) {
        if (v > rt) rt = v;
      }
    } else if (bid >= 1 && bid <= 15 && raw >= 48) {
      activeButtons.add(bid);
    }
  }

  const resolve = (pos: number, neg: number): number => {
    if (options.snappyJoystick && pos > 0.02 && neg > 0.02) {
      return pos >= neg ? pos : -neg;
    }
    return pos - neg;
  };

  const clampStick = (x: number, y: number): [number, number] => {
    if (options.squareJoystick) {
      return [Math.max(-1, Math.min(1, x)), Math.max(-1, Math.min(1, y))];
    }
    const mag = Math.hypot(x, y);
    if (mag > 1) return [x / mag, y / mag];
    return [x, y];
  };

  const [lx, ly] = clampStick(resolve(ls[3], ls[2]), resolve(ls[0], ls[1]));
  const [rx, ry] = clampStick(resolve(rs[3], rs[2]), resolve(rs[0], rs[1]));

  return { lx, ly, rx, ry, lt, rt, maxAnalogRaw, activeButtons };
}

function StickPad({
  title,
  x,
  y,
  square,
}: {
  title: string;
  x: number;
  y: number;
  square: boolean;
}) {
  const active = Math.abs(x) > 0.02 || Math.abs(y) > 0.02;
  const cx = 48 + Math.max(-1, Math.min(1, x)) * 36;
  const cy = 48 - Math.max(-1, Math.min(1, y)) * 36;

  return (
    <div className="flex flex-col items-center gap-1.5">
      <CapsLabel>{title}</CapsLabel>
      <div
        className={`relative h-[92px] w-[92px] border transition-colors ${
          square ? 'rounded-xl' : 'rounded-full'
        } ${active ? 'border-accent bg-accent/10' : 'border-[#1E2430] bg-[#0E1116]'}`}
      >
        <svg viewBox="0 0 96 96" className="h-full w-full block">
          {/* Crosshairs */}
          <line x1={8} y1={48} x2={88} y2={48} stroke="#1E2430" strokeWidth={1} />
          <line x1={48} y1={8} x2={48} y2={88} stroke="#1E2430" strokeWidth={1} />
          {/* Inner 50% ring/box */}
          {square ? (
            <rect
              x={30}
              y={30}
              width={36}
              height={36}
              rx={5}
              fill="none"
              stroke="#1E2430"
              strokeDasharray="2 2"
            />
          ) : (
            <circle
              cx={48}
              cy={48}
              r={18}
              fill="none"
              stroke="#1E2430"
              strokeDasharray="2 2"
            />
          )}
          {/* Vector line from center */}
          {active && (
            <line
              x1={48}
              y1={48}
              x2={cx}
              y2={cy}
              stroke="var(--accent)"
              strokeWidth={2}
              strokeOpacity={0.7}
            />
          )}
          {/* Center dot */}
          <circle cx={48} cy={48} r={2.2} fill="#555D6D" />
          {/* Thumbstick dot */}
          {active && <circle cx={cx} cy={cy} r={10} fill="var(--accent)" fillOpacity={0.2} />}
          <circle
            cx={cx}
            cy={cy}
            r={6}
            fill={active ? 'var(--accent)' : '#858E9E'}
            stroke="#12161E"
            strokeWidth={2}
          />
        </svg>
      </div>
      <div
        className={`font-mono text-[11px] tabular-nums ${
          active ? 'font-semibold text-ink' : 'text-muted'
        }`}
      >
        {x >= 0 ? `+${x.toFixed(2)}` : x.toFixed(2)}, {y >= 0 ? `+${y.toFixed(2)}` : y.toFixed(2)}
      </div>
    </div>
  );
}

function TriggerBar({ label, value }: { label: string; value: number }) {
  const clamped = Math.max(0, Math.min(1, value));
  const active = clamped > 0.02;
  return (
    <div className="flex items-center gap-2.5">
      <span
        className={`w-7 shrink-0 font-mono text-[11.5px] font-bold ${
          active ? 'text-accent' : 'text-muted'
        }`}
      >
        {label}
      </span>
      <div className="h-2 flex-1 overflow-hidden rounded-full bg-track">
        <div
          className="h-full rounded-full transition-[width] duration-75"
          style={{
            width: `${(clamped * 100).toFixed(1)}%`,
            backgroundColor: active ? 'var(--accent)' : '#555D6D',
          }}
        />
      </div>
      <span
        className={`w-10 shrink-0 text-right font-mono text-[11.5px] tabular-nums ${
          active ? 'font-semibold text-ink' : 'text-muted'
        }`}
      >
        {Math.round(clamped * 100)}%
      </span>
    </div>
  );
}

const DIGITAL_INDICATORS: readonly { id: number; label: string; color?: string }[] = [
  { id: 1, label: 'A', color: '#22C55E' },
  { id: 2, label: 'B', color: '#EF4444' },
  { id: 3, label: 'X', color: '#3B82F6' },
  { id: 4, label: 'Y', color: '#EAB308' },
  { id: 14, label: 'LB' },
  { id: 15, label: 'RB' },
  { id: 5, label: 'D↑' },
  { id: 6, label: 'D↓' },
  { id: 7, label: 'D←' },
  { id: 8, label: 'D→' },
  { id: 9, label: 'Start' },
  { id: 10, label: 'Back' },
];

export interface VirtualGamepadTesterProps {
  state: LiveGamepadState;
  squareJoystick: boolean;
  isLive: boolean;
  xinputEnabled: boolean;
}

export function VirtualGamepadTester({
  state,
  squareJoystick,
  xinputEnabled,
}: VirtualGamepadTesterProps) {
  return (
    <div className="flex flex-col gap-3 border-t border-[#1E2430] pt-4">
      <div className="flex items-center justify-between gap-2">
        <CapsLabel>Live Joystick Tester</CapsLabel>
        {!xinputEnabled && <StatusPill tone="warn">Preview</StatusPill>}
      </div>

      {/* Dual Sticks */}
      <div className="flex items-center justify-around gap-3 py-1">
        <StickPad title="Left Stick" x={state.lx} y={state.ly} square={squareJoystick} />
        <StickPad title="Right Stick" x={state.rx} y={state.ry} square={squareJoystick} />
      </div>

      {/* Analog Triggers */}
      <div className="flex flex-col gap-2 border-t border-[#1E2430] pt-3">
        <TriggerBar label="LT" value={state.lt} />
        <TriggerBar label="RT" value={state.rt} />
      </div>

      {/* Digital Buttons Strip */}
      <div className="flex flex-wrap gap-1 border-t border-[#1E2430] pt-3">
        {DIGITAL_INDICATORS.map((btn) => {
          const on = state.activeButtons.has(btn.id);
          return (
            <span
              key={btn.id}
              className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono text-[10.5px] font-semibold transition-colors ${
                on
                  ? 'border-accent bg-accent text-on-accent'
                  : 'border-[#1E2430] bg-[#0E1116] text-muted'
              }`}
            >
              {btn.color && (
                <span
                  className="h-2 w-2 shrink-0 rounded-full"
                  style={{ backgroundColor: on ? '#1A1A1A' : btn.color }}
                />
              )}
              {btn.label}
            </span>
          );
        })}
      </div>
    </div>
  );
}
