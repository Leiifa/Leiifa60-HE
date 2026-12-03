import { useMemo } from 'react';
import type {
  ApplyDiffProgress,
  DraftChangeArea,
  DraftChangeItem,
} from '@/hid';
import { Icon, type IconName } from './Icon';
import { Button, CapsLabel, InfoBox, Modal, StatusPill } from './ui';

export interface ChangeReviewModalProps {
  open: boolean;
  changes: readonly DraftChangeItem[];
  opCount: number;
  profileIndex: number;
  profileName: string;
  saving: boolean;
  progress: ApplyDiffProgress | null;
  onClose: () => void;
  onRevertAll: () => void;
  onConfirmSave: () => Promise<unknown>;
}

const AREA_META: Record<DraftChangeArea, { label: string; icon: IconName }> = {
  options: { label: 'Global Hardware Options', icon: 'settings' },
  actuation: { label: 'Actuation & Rapid Trigger', icon: 'actuation' },
  keymap: { label: 'Key Remap (Layers)', icon: 'remap' },
  advanced: { label: 'Advanced Keys', icon: 'advanced' },
  macros: { label: 'Macros (128-Node Pool)', icon: 'doc' },
  gamepad: { label: 'Analog Gamepad', icon: 'mouse' },
  lighting: { label: 'Layered RGB Lighting', icon: 'lighting' },
  indicators: { label: 'v2.09 Smart Indicators', icon: 'fx-reactive' },
};

export function ChangeReviewModal({
  open,
  changes,
  opCount,
  profileIndex,
  profileName,
  saving,
  progress,
  onClose,
  onRevertAll,
  onConfirmSave,
}: ChangeReviewModalProps) {
  const grouped = useMemo(() => {
    const map = new Map<DraftChangeArea, DraftChangeItem[]>();
    for (const ch of changes) {
      const list = map.get(ch.area) ?? [];
      list.push(ch);
      map.set(ch.area, list);
    }
    return Array.from(map.entries());
  }, [changes]);

  const pct =
    progress && progress.total > 0
      ? Math.round((progress.current / progress.total) * 100)
      : 0;

  return (
    <Modal
      open={open}
      onClose={onClose}
      closable={!saving}
      title="Review & Save Changes to Keyboard"
      maxWidthClass="max-w-[620px]"
    >
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2 text-[12.5px] text-body">
          <span>
            Only the modified ranges for{' '}
            <strong className="text-ink">
              P{profileIndex + 1} · {profileName}
            </strong>{' '}
            are written under exclusive HID lock (60 Hz polling pauses briefly during write).
          </span>
          <StatusPill tone="accent" dot={false}>
            {changes.length} change{changes.length === 1 ? '' : 's'} · {opCount} HID op
            {opCount === 1 ? '' : 's'}
          </StatusPill>
        </div>

        {/* Grouped Plain-English Diff List */}
        {changes.length === 0 ? (
          <InfoBox tone="neutral" icon="check">
            No pending changes. Your draft matches the keyboard.
          </InfoBox>
        ) : (
          <div className="max-h-[340px] overflow-y-auto rounded-lg border border-line-subtle bg-field p-3 flex flex-col gap-3">
            {grouped.map(([area, items]) => {
              const meta = AREA_META[area];
              return (
                <div key={area} className="flex flex-col gap-1.5">
                  <div className="flex items-center gap-1.5 border-b border-line-subtle pb-1">
                    <Icon name={meta.icon} size={13} className="text-accent" />
                    <CapsLabel>{meta.label}</CapsLabel>
                    <span className="ml-auto font-mono text-[10.5px] text-muted">
                      {items.length}
                    </span>
                  </div>
                  <ul className="flex flex-col gap-1 pl-1">
                    {items.map((item) => (
                      <li
                        key={item.id}
                        className="flex items-start gap-2 text-[12.5px] leading-snug text-ink"
                      >
                        <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-accent" />
                        <span>{item.text}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              );
            })}
          </div>
        )}

        {/* Live Save Progress */}
        {saving && (
          <div className="flex flex-col gap-1.5 rounded-lg border border-accent/50 bg-field p-3">
            <div className="flex items-center justify-between text-[12px]">
              <span className="font-medium text-ink">
                {progress?.message ?? 'Acquiring exclusive HID lock…'}
              </span>
              <span className="font-mono text-accent tabular-nums">{pct}%</span>
            </div>
            <div className="h-2 w-full rounded-full bg-track overflow-hidden">
              <div
                className="h-full bg-accent transition-[width] duration-150"
                style={{ width: `${Math.max(8, pct)}%` }}
              />
            </div>
          </div>
        )}

        {/* Footer Actions */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line-subtle pt-3">
          <Button
            variant="ghost"
            size="sm"
            disabled={saving || changes.length === 0}
            onClick={() => {
              onRevertAll();
              onClose();
            }}
          >
            Revert All
          </Button>
          <div className="flex items-center gap-2">
            <Button variant="secondary" disabled={saving} onClick={onClose}>
              Keep Editing
            </Button>
            <Button
              variant="primary"
              icon="check"
              disabled={saving || changes.length === 0}
              onClick={() => void onConfirmSave()}
            >
              {saving ? 'Writing to Keyboard…' : 'Confirm & Save to Keyboard'}
            </Button>
          </div>
        </div>
      </div>
    </Modal>
  );
}
