import { CapsLabel } from '@/components/ui';
import { Icon } from '@/components/Icon';

export type DksAction = 0 | 1 | 2 | 3; // 0=Hold, 1=Press, 2=Release, 3=Tap

export const DKS_STAGE_HEADERS: readonly { label: string; sub: string }[] = [
  { label: '↓ Shallow', sub: 'Actuation' },
  { label: '↓ Bottom', sub: 'Full press' },
  { label: '↑ Release', sub: 'Lift from bot' },
  { label: '↑ Top', sub: 'Full release' },
];

export function getDksStageAction(rowBitmap: number, stage: number): DksAction {
  return (((rowBitmap >>> (stage * 2)) & 0x03) as DksAction);
}

export function setDksStageAction(rowBitmap: number, stage: number, action: DksAction): number {
  const mask = ~(0x03 << (stage * 2));
  return ((rowBitmap & mask) | ((action & 0x03) << (stage * 2))) & 0xff;
}

export function cycleDksStageAction(cur: DksAction): DksAction {
  // Cycle: Hold(0) -> Press(1) -> Release(2) -> Tap(3) -> Hold(0)
  return (((cur + 1) % 4) as DksAction);
}

/**
 * Computes whether a key is conceptually held down across each stage so the UI
 * can draw a continuous amber span between Press (1) and Release (2).
 */
function computeHeldSpan(rowBitmap: number): [boolean, boolean, boolean, boolean] {
  const held: [boolean, boolean, boolean, boolean] = [false, false, false, false];
  let down = false;
  for (let s = 0; s < 4; s++) {
    const a = getDksStageAction(rowBitmap, s);
    if (a === 1) {
      down = true;
      held[s] = true;
    } else if (a === 2) {
      held[s] = false;
      down = false;
    } else if (a === 0) {
      held[s] = down;
    } else {
      // Tap
      held[s] = false;
    }
  }
  return held;
}

export interface DksMatrixEditorProps {
  keycodes: [number, number, number, number];
  bitmap: [number, number, number, number];
  bottomOutMm: number;
  maxTravelMm: number;
  pickingRow: number | null;
  formatKeycode: (code: number) => string;
  onSelectPickRow: (rowIdx: number | null) => void;
  onChangeKeycodes: (next: [number, number, number, number]) => void;
  onChangeBitmap: (next: [number, number, number, number]) => void;
  onChangeBottomOutMm: (mm: number) => void;
  disabled?: boolean;
}

export function DksMatrixEditor({
  keycodes,
  bitmap,
  bottomOutMm,
  maxTravelMm,
  pickingRow,
  formatKeycode,
  onSelectPickRow,
  onChangeKeycodes,
  onChangeBitmap,
  onChangeBottomOutMm,
  disabled = false,
}: DksMatrixEditorProps) {
  const applyPreset = (
    presetKeycodes: [number, number, number, number],
    presetBitmap: [number, number, number, number],
    presetBottomMm: number,
  ) => {
    onChangeKeycodes(presetKeycodes);
    onChangeBitmap(presetBitmap);
    onChangeBottomOutMm(Math.min(maxTravelMm, presetBottomMm));
  };

  return (
    <div className="flex flex-col gap-3">
      {/* Quick DKS Presets */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <CapsLabel>4-point press and release matrix</CapsLabel>
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={disabled}
            onClick={() =>
              applyPreset(
                [0x18, 0x7c, 0, 0], // W + L-Shift
                [0b10_00_00_01, 0b10_10_01_00, 0, 0],
                3.2,
              )
            }
            className="rounded-md border border-line bg-field px-2 py-0.5 text-[11px] font-medium text-body hover:border-accent hover:text-ink cursor-pointer"
          >
            Walk + Sprint
          </button>
          <button
            type="button"
            disabled={disabled}
            onClick={() =>
              applyPreset(
                [keycodes[0] || 0x06, keycodes[1] || 0x07, 0, 0],
                [0b00_00_00_11, 0b10_10_01_00, 0, 0],
                3.0,
              )
            }
            className="rounded-md border border-line bg-field px-2 py-0.5 text-[11px] font-medium text-body hover:border-accent hover:text-ink cursor-pointer"
          >
            Tap / Hold Deep
          </button>
          <button
            type="button"
            disabled={disabled}
            onClick={() =>
              applyPreset(
                [keycodes[0] || 0x06, keycodes[1] || 0x13, 0, 0],
                [0b00_00_00_11, 0b11_00_00_00, 0, 0],
                3.0,
              )
            }
            className="rounded-md border border-line bg-field px-2 py-0.5 text-[11px] font-medium text-body hover:border-accent hover:text-ink cursor-pointer"
          >
            Press + Release Tap
          </button>
        </div>
      </div>

      {/* Column headers */}
      <div className="grid grid-cols-[112px_repeat(4,minmax(0,1fr))] items-end gap-1.5 px-1">
        <span className="text-[10.5px] font-semibold uppercase tracking-wider text-muted">
          Output Key
        </span>
        {DKS_STAGE_HEADERS.map((col, idx) => (
          <div key={col.label} className="text-center">
            <div className="font-mono text-[10.5px] font-bold text-ink">{col.label}</div>
            <div className="font-mono text-[9.5px] text-muted">
              {idx === 1 || idx === 2 ? `${bottomOutMm.toFixed(2)} mm` : col.sub}
            </div>
          </div>
        ))}
      </div>

      {/* 4 Output Key Rows */}
      <div className="flex flex-col gap-1.5">
        {[0, 1, 2, 3].map((rowIdx) => {
          const code = keycodes[rowIdx];
          const rowBmp = bitmap[rowIdx];
          const heldSpan = computeHeldSpan(rowBmp);
          const isPicking = pickingRow === rowIdx;

          return (
            <div
              key={rowIdx}
              className="grid grid-cols-[112px_repeat(4,minmax(0,1fr))] items-center gap-1.5 rounded-lg border border-line-subtle bg-field p-1.5"
            >
              {/* Output keycode picker trigger */}
              <div className="flex items-center gap-1 min-w-0">
                <button
                  type="button"
                  disabled={disabled}
                  onClick={() => onSelectPickRow(isPicking ? null : rowIdx)}
                  className={`flex h-8 flex-1 min-w-0 items-center justify-between gap-1 rounded-md border px-2 text-[11.5px] font-medium transition-colors cursor-pointer ${
                    isPicking
                      ? 'border-accent bg-panel-hi text-accent'
                      : code !== 0
                      ? 'border-line bg-panel text-ink hover:border-accent/60'
                      : 'border-line-subtle bg-chrome text-muted hover:border-line'
                  }`}
                >
                  <span className="truncate">
                    {code !== 0 ? formatKeycode(code) : `Key ${rowIdx + 1}`}
                  </span>
                </button>
                {code !== 0 && (
                  <button
                    type="button"
                    disabled={disabled}
                    aria-label={`Clear DKS row ${rowIdx + 1}`}
                    onClick={() => {
                      const nextKc = [...keycodes] as [number, number, number, number];
                      const nextBmp = [...bitmap] as [number, number, number, number];
                      nextKc[rowIdx] = 0;
                      nextBmp[rowIdx] = 0;
                      onChangeKeycodes(nextKc);
                      onChangeBitmap(nextBmp);
                    }}
                    className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-muted hover:bg-bad-bg hover:text-bad cursor-pointer"
                  >
                    <Icon name="close" size={11} />
                  </button>
                )}
              </div>

              {/* 4 stage action buttons */}
              {[0, 1, 2, 3].map((stageIdx) => {
                const action = getDksStageAction(rowBmp, stageIdx);
                const isHeldBridge = action === 0 && heldSpan[stageIdx];
                const cellDisabled = disabled || code === 0;

                let label = '·';
                let cls = 'border-line-subtle bg-chrome text-faint hover:border-line hover:text-muted';
                if (action === 1) {
                  label = 'Press';
                  cls = 'border-accent bg-accent text-on-accent font-bold';
                } else if (action === 2) {
                  label = 'Release';
                  cls = 'border-ok-border bg-ok-bg text-ok font-semibold';
                } else if (action === 3) {
                  label = 'Tap';
                  cls = 'border-accent/80 bg-accent/25 text-accent font-bold';
                } else if (isHeldBridge) {
                  label = '━━ Hold';
                  cls = 'border-accent/40 bg-accent/15 text-accent font-medium';
                }

                return (
                  <button
                    key={stageIdx}
                    type="button"
                    disabled={cellDisabled}
                    title="Click to cycle: Hold, Press, Release, Tap"
                    onClick={() => {
                      const nextAction = cycleDksStageAction(action);
                      const nextBmp = [...bitmap] as [number, number, number, number];
                      nextBmp[rowIdx] = setDksStageAction(rowBmp, stageIdx, nextAction);
                      onChangeBitmap(nextBmp);
                    }}
                    className={`h-8 rounded-md border text-[11px] font-mono transition-colors ${cls} ${
                      cellDisabled ? 'opacity-35 cursor-not-allowed' : 'cursor-pointer'
                    }`}
                  >
                    {label}
                  </button>
                );
              })}
            </div>
          );
        })}
      </div>

      {/* Bottom-out depth control */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line-subtle bg-field px-3 py-2.5">
        <div className="min-w-0">
          <div className="text-[12.5px] font-semibold text-ink">Bottom-out threshold</div>
          <div className="text-[11px] text-muted">
            Depth where Stage 2 (↓ Bottom) triggers and Stage 3 (↑ Release) resets.
          </div>
        </div>
        <div className="flex items-center gap-2.5">
          <input
            type="range"
            min={0.5}
            max={Number(maxTravelMm.toFixed(2))}
            step={0.05}
            disabled={disabled}
            value={bottomOutMm}
            onChange={(e) => onChangeBottomOutMm(Number(e.target.value))}
            className="w-28 sm:w-36"
          />
          <span className="w-16 text-right font-mono text-[13px] font-bold text-accent tabular-nums">
            {bottomOutMm.toFixed(2)} mm
          </span>
        </div>
      </div>

      <p className="text-[11.5px] text-muted">
        Click any matrix cell to cycle through <span className="text-ink font-mono">Hold</span>,{' '}
        <span className="text-accent font-mono">Press</span>,{' '}
        <span className="text-ok font-mono">Release</span>, and{' '}
        <span className="text-accent font-mono">Tap</span>.
      </p>
    </div>
  );
}
