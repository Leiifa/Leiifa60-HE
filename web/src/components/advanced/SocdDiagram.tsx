import { CapsLabel } from '@/components/ui';
import { keyByIndex } from '@/layout/keys61';

export interface SocdDiagramProps {
  key1: number | null;
  key2: number | null;
  /** libhmk NullBind behavior: 0=Last Input, 1=Key 1 Priority, 2=Key 2 Priority, 3=Neutral, 4=Rappy Snappy (Depth) */
  behavior: number;
  depth1Mm?: number;
  depth2Mm?: number;
  maxTravelMm?: number;
}

const BEHAVIOR_DESCRIPTIONS: Record<
  number,
  { title: string; rule: string; bothHeldOutcome: (k1: string, k2: string) => string }
> = {
  0: {
    title: 'Last Input Priority (Null Bind)',
    rule: 'When both keys are pressed together, the most recently pressed key wins immediately while suppressing the first.',
    bothHeldOutcome: (k1, k2) => `Hold ${k1}, tap ${k2} → ${k2} wins`,
  },
  1: {
    title: 'Key 1 Absolute Priority',
    rule: 'Primary key always takes priority whenever both opposing keys are actuated simultaneously.',
    bothHeldOutcome: (k1, k2) => `${k1} + ${k2} → ${k1} always wins`,
  },
  2: {
    title: 'Key 2 Absolute Priority',
    rule: 'Secondary key always takes priority whenever both opposing keys are actuated simultaneously.',
    bothHeldOutcome: (k1, k2) => `${k1} + ${k2} → ${k2} always wins`,
  },
  3: {
    title: 'Neutral Resolution (Tournament Legal)',
    rule: 'Holding both opposing keys simultaneously cancels both outputs to neutral (0 input).',
    bothHeldOutcome: (k1, k2) => `${k1} + ${k2} → Neutral (neither)`,
  },
  4: {
    title: 'Rappy Snappy (Analog Depth Priority)',
    rule: 'Continuously compares real-time Hall sensor depth and activates whichever key is pressed deeper.',
    bothHeldOutcome: (k1, k2) => `${k1} vs ${k2} → Deeper press wins`,
  },
};

export function SocdDiagram({
  key1,
  key2,
  behavior,
  depth1Mm = 0,
  depth2Mm = 0,
  maxTravelMm = 4.0,
}: SocdDiagramProps) {
  const k1Name = key1 !== null ? keyByIndex(key1)?.shortLabel ?? `#${key1}` : 'Key 1';
  const k2Name = key2 !== null ? keyByIndex(key2)?.shortLabel ?? `#${key2}` : 'Key 2';
  const info = BEHAVIOR_DESCRIPTIONS[behavior] ?? BEHAVIOR_DESCRIPTIONS[0];

  const p1 = depth1Mm > 0.12;
  const p2 = depth2Mm > 0.12;

  let activeWinner: 'k1' | 'k2' | 'neutral' | 'idle' = 'idle';
  if (p1 && !p2) {
    activeWinner = 'k1';
  } else if (p2 && !p1) {
    activeWinner = 'k2';
  } else if (p1 && p2) {
    if (behavior === 1) activeWinner = 'k1';
    else if (behavior === 2) activeWinner = 'k2';
    else if (behavior === 3) activeWinner = 'neutral';
    else if (behavior === 4) {
      activeWinner = depth1Mm >= depth2Mm ? 'k1' : 'k2';
    } else {
      activeWinner = depth2Mm >= depth1Mm ? 'k2' : 'k1';
    }
  }

  const frac1 = Math.min(100, Math.max(0, (depth1Mm / maxTravelMm) * 100));
  const frac2 = Math.min(100, Math.max(0, (depth2Mm / maxTravelMm) * 100));

  return (
    <div className="flex flex-col gap-2.5 border-t border-[#1E2430] pt-3.5">
      <div className="flex items-center justify-between gap-2">
        <CapsLabel>Resolution Preview</CapsLabel>
        <span className="font-mono text-[11px] font-semibold text-accent">
          {info.bothHeldOutcome(k1Name, k2Name)}
        </span>
      </div>

      {/* Visual Key 1 vs Key 2 -> Output diagram */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-2.5">
        <div
          className={`flex flex-col gap-1.5 rounded-lg border px-2.5 py-2 transition-colors ${
            activeWinner === 'k1'
              ? 'border-accent bg-accent/15'
              : 'border-[#1E2430] bg-[#0E1116]'
          }`}
        >
          <div className="flex items-center justify-between">
            <span className="text-[10.5px] font-semibold uppercase tracking-wider text-muted">
              Key 1
            </span>
            <span className="font-mono text-[11px] font-bold text-ink">{k1Name}</span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-track">
            <div
              className="h-full rounded-full transition-[width] duration-75"
              style={{
                width: `${frac1.toFixed(0)}%`,
                backgroundColor: activeWinner === 'k1' ? 'var(--accent)' : '#858E9E',
              }}
            />
          </div>
          <div className="font-mono text-[10px] text-muted tabular-nums">
            {depth1Mm.toFixed(2)} mm
          </div>
        </div>

        {/* Center resolver pill */}
        <div className="flex flex-col items-center gap-1 px-1">
          <div
            className={`rounded-md border px-2 py-1 font-mono text-[10.5px] font-bold whitespace-nowrap ${
              activeWinner === 'idle'
                ? 'border-[#1E2430] bg-[#0E1116] text-muted'
                : activeWinner === 'neutral'
                ? 'border-warn-border bg-warn-bg text-warn'
                : 'border-accent bg-accent text-on-accent'
            }`}
          >
            {activeWinner === 'idle'
              ? behavior === 4
                ? 'DEPTH'
                : 'SOCD'
              : activeWinner === 'neutral'
              ? 'NEUTRAL'
              : activeWinner === 'k1'
              ? `OUT: ${k1Name}`
              : `OUT: ${k2Name}`}
          </div>
          <span className="font-mono text-[10px] text-faint">
            {behavior === 4 ? 'LIVE COMPARE' : 'BOTH HELD'}
          </span>
        </div>

        <div
          className={`flex flex-col gap-1.5 rounded-lg border px-2.5 py-2 transition-colors ${
            activeWinner === 'k2'
              ? 'border-accent bg-accent/15'
              : 'border-[#1E2430] bg-[#0E1116]'
          }`}
        >
          <div className="flex items-center justify-between">
            <span className="text-[10.5px] font-semibold uppercase tracking-wider text-muted">
              Key 2
            </span>
            <span className="font-mono text-[11px] font-bold text-ink">{k2Name}</span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-track">
            <div
              className="h-full rounded-full transition-[width] duration-75"
              style={{
                width: `${frac2.toFixed(0)}%`,
                backgroundColor: activeWinner === 'k2' ? 'var(--accent)' : '#858E9E',
              }}
            />
          </div>
          <div className="font-mono text-[10px] text-muted tabular-nums">
            {depth2Mm.toFixed(2)} mm
          </div>
        </div>
      </div>

      <p className="text-[11.5px] leading-relaxed text-muted">{info.rule}</p>
    </div>
  );
}
