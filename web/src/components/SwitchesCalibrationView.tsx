import { useEffect, useMemo, useState } from 'react';
import { KEYS_61, KEY_COUNT } from '@/layout/keys61';
import { SWITCH_TRAVEL_PRESETS, type SwitchTravelMm } from '@/hid';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from './Keyboard61';
import { Icon } from './Icon';
import {
  Button,
  Card,
  CardTitle,
  HelpDot,
  InfoBox,
  SpecRow,
  StatusPill,
} from './ui';

function switchTintForTravel(travelMm: number): string | undefined {
  if (travelMm <= 3.45) return 'rgba(79, 191, 154, 0.22)'; // 3.4 mm mint
  if (travelMm >= 3.85) return 'rgba(224, 160, 64, 0.22)'; // 4.0 mm amber
  return undefined; // 3.5 mm neutral factory
}

export function SwitchesCalibrationView() {
  const {
    source,
    draft,
    dirtyKeys,
    selectedKeys,
    handleKeyClick,
    setKeySelected,
    setSelectedKeys,
    selectAllKeys,
    selectWasdKeys,
    clearKeySelection,
    localPrefs,
    setKeyTravelMm,
    getTravelMm,
    calibration,
    startCalibration,
    finishCalibration,
    cancelCalibration,
    boardFinish,
    accentHex,
    demoKeyPressStart,
    demoKeyPressEnd,
    addToast,
  } = useStudio();
  const { depthsMm } = useTelemetry();

  const isDemo = source === 'demo';
  const [confirmIncompleteSave, setConfirmIncompleteSave] = useState(false);

  // Capture keyboard events with preventDefault() while guided calibration is active
  useEffect(() => {
    if (!calibration?.active) {
      setConfirmIncompleteSave(false);
      return;
    }
    const prevent = (e: KeyboardEvent) => {
      e.preventDefault();
      if (!isDemo) {
        e.stopPropagation();
      }
    };
    window.addEventListener('keydown', prevent, { capture: true });
    window.addEventListener('keyup', prevent, { capture: true });
    return () => {
      window.removeEventListener('keydown', prevent, { capture: true });
      window.removeEventListener('keyup', prevent, { capture: true });
    };
  }, [calibration?.active, isDemo]);

  const targets = useMemo(
    () => Array.from(selectedKeys).sort((a, b) => a - b),
    [selectedKeys],
  );
  const hasSelection = targets.length > 0;

  const flaggedKeys = useMemo(() => {
    if (!draft?.keyCal) return [];
    const out: number[] = [];
    for (let i = 0; i < draft.keyCal.length; i++) {
      if (draft.keyCal[i].needsCalibration || draft.keyCal[i].isUnsavedExpansion) {
        out.push(i);
      }
    }
    return out;
  }, [draft?.keyCal]);

  const calTargetSet = useMemo(
    () => new Set(calibration?.targets ?? []),
    [calibration?.targets],
  );

  const keyMeta = useMemo<readonly (KeyVisualMeta | undefined)[]>(() => {
    return KEYS_61.map((k) => {
      const travel = getTravelMm(k.index);
      let calState: 'pending' | 'done' | 'flagged' | undefined;
      if (calibration?.active && calTargetSet.has(k.index)) {
        calState = calibration.pressed.has(k.index) ? 'done' : 'pending';
      } else if (draft?.keyCal?.[k.index]?.needsCalibration) {
        calState = 'flagged';
      }
      return {
        cornerLabel: `${travel.toFixed(1)}`,
        tintColor: calibration?.active ? undefined : switchTintForTravel(travel),
        calibrationState: calState,
      };
    });
  }, [calibration, calTargetSet, draft?.keyCal, getTravelMm]);

  const liveCalRows = useMemo(() => {
    if (!calibration?.active) return [];
    const rows = calibration.targets.map((idx) => ({
      idx,
      depth: depthsMm[idx] ?? 0,
      travel: getTravelMm(idx),
      done: calibration.pressed.has(idx),
    }));
    rows.sort((a, b) => b.depth - a.depth);
    return rows.slice(0, 5);
  }, [calibration, depthsMm, getTravelMm]);

  if (!draft) {
    return (
      <Card>
        <InfoBox tone="neutral" icon="info" title="LeiifaMLv2 mode required">
          Connect MAD60 HE V2 running LeiifaMLv2 to set per-key switch travel and run guided
          calibration.
        </InfoBox>
      </Card>
    );
  }

  const keyCal = draft.keyCal ?? [];
  const savedCount = keyCal.filter((c) => c.isSaved).length;
  const hasOnboardSwitchTypes = draft.switchTypes !== null;
  const sharedTravel: number | null =
    hasSelection &&
    targets.every((k) => Math.abs(getTravelMm(k) - getTravelMm(targets[0])) < 0.02)
      ? getTravelMm(targets[0])
      : null;

  const handleAssignTravel = (travelMm: SwitchTravelMm, switchTypeId: number) => {
    if (!hasSelection) return;
    setKeyTravelMm(targets, travelMm, switchTypeId);
    addToast(
      'ok',
      `Assigned ${travelMm.toFixed(1)} mm travel`,
      hasOnboardSwitchTypes
        ? `Updated ${targets.length} ${targets.length === 1 ? 'key' : 'keys'}. Synced to onboard memory and included in JSON backups.`
        : `Updated ${targets.length} ${targets.length === 1 ? 'key' : 'keys'}. Saved in browser storage and included in JSON backups.`,
    );
  };

  const calDoneCount = calibration?.pressed.size ?? 0;
  const calTotalCount = calibration?.targets.length ?? 0;
  const calAllDone = calTotalCount > 0 && calDoneCount >= calTotalCount;

  const handleFinishCalibration = () => {
    if (!calAllDone && !confirmIncompleteSave) {
      setConfirmIncompleteSave(true);
      addToast(
        'warn',
        `Only ${calDoneCount} of ${calTotalCount} keys pressed`,
        'Press the remaining amber keys all the way down first, or click "Save anyway" to save now.',
      );
      return;
    }
    setConfirmIncompleteSave(false);
    void finishCalibration();
  };

  return (
    <div className="flex flex-col gap-4 w-full">
      {/* Active Calibration Capture Banner */}
      {calibration?.active && (
        <div className="rounded-xl border-2 border-warn bg-warn-bg/65 p-4 flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <Icon name="warning" size={18} className="text-warn" />
              <div>
                <div className="text-[14px] font-bold text-ink">
                  Guided calibration active · Browser keyboard capture on
                </div>
                <div className="text-[12px] text-ink/90">
                  Press each amber key firmly all the way down until it turns green. Normal typing
                  in this tab is paused while calibration runs.
                </div>
              </div>
            </div>
            <div className="font-mono text-[18px] font-bold text-ink tabular-nums">
              <span className={calAllDone ? 'text-ok' : 'text-accent'}>
                {calDoneCount}
              </span>{' '}
              / {calTotalCount} keys
            </div>
          </div>

          <InfoBox tone="warn" icon="info">
            Your browser cannot block operating system shortcuts such as{' '}
            <kbd className="rounded border border-line bg-panel px-1 font-mono text-[11px]">Win</kbd>{' '}
            or{' '}
            <kbd className="rounded border border-line bg-panel px-1 font-mono text-[11px]">Alt+Tab</kbd>{' '}
            during full-board calibration. Press <code className="font-mono">Win</code> briefly by
            itself, or select individual keys when calibrating swapped switches.
          </InfoBox>
        </div>
      )}

      {/* Floating 61-Key Board directly on obsidian canvas (matching desktop) */}
      <div className="mx-auto w-full max-w-[880px]">
        <Keyboard61
          mode="switches"
          finish={boardFinish}
          accentHex={accentHex}
          depthsMm={depthsMm}
          perKeyTravelMm={localPrefs.switchTravelMm}
          keyMeta={keyMeta}
          layer0Keymap={draft.keymaps[0]}
          selectedKeys={calibration?.active ? undefined : selectedKeys}
          dirtyKeys={dirtyKeys}
          onKeyClick={calibration?.active ? undefined : handleKeyClick}
          onKeyDragSelect={calibration?.active ? undefined : setKeySelected}
          onKeyPressStart={isDemo ? demoKeyPressStart : undefined}
          onKeyPressEnd={isDemo ? demoKeyPressEnd : undefined}
        />
      </div>

      {/* Single-Line Section Action Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#1E2430] bg-[#12161E] px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-3 min-w-0">
          <span className="font-display text-[14px] font-semibold text-ink whitespace-nowrap">
            Calibration
          </span>
          <span className="h-4 w-px bg-[#232938]" aria-hidden="true" />
          <StatusPill
            tone={flaggedKeys.length > 0 ? 'warn' : 'ok'}
            dot={false}
          >
            {flaggedKeys.length > 0
              ? `${flaggedKeys.length} need calibration`
              : `${savedCount} / ${KEY_COUNT} calibrated`}
          </StatusPill>
        </div>

        {!calibration?.active && (
          <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
            {flaggedKeys.length > 0 && (
              <button
                type="button"
                onClick={() => setSelectedKeys(flaggedKeys)}
                className="rounded-md border border-warn-border bg-warn-bg/60 px-2.5 py-1 font-medium text-warn hover:bg-warn-bg cursor-pointer"
              >
                Select flagged ({flaggedKeys.length})
              </button>
            )}
            <button
              type="button"
              onClick={selectWasdKeys}
              className="rounded-md px-2.5 py-1 font-medium text-body hover:bg-[#1C222E] hover:text-ink cursor-pointer"
            >
              WASD
            </button>
            <button
              type="button"
              onClick={selectAllKeys}
              className="rounded-md px-2.5 py-1 font-medium text-body hover:bg-[#1C222E] hover:text-ink cursor-pointer"
            >
              All 61
            </button>
            <button
              type="button"
              onClick={clearKeySelection}
              className="rounded-md px-2.5 py-1 font-medium text-muted hover:bg-[#1C222E] hover:text-ink cursor-pointer"
            >
              Clear
            </button>
          </div>
        )}
      </div>

      {/* Bottom Grid: Per-Key Switch Travel Assignment + Guided Calibration Controller */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-5">
        {/* Left (3 cols): Switch Travel Selector OR Live Calibration Rows */}
        <Card className="lg:col-span-3 flex flex-col gap-3">
          {calibration?.active ? (
            <>
              <CardTitle icon="rapid">Live calibration depth</CardTitle>
              <p className="text-[12px] text-muted">
                Press each key all the way down until it turns green. Click Finish &amp; save with your mouse
                when done.
              </p>
              <div className="flex flex-col gap-2 rounded-lg border border-line-subtle bg-field p-3">
                {liveCalRows.map((row) => {
                  const key = KEYS_61[row.idx];
                  const pct = Math.min(100, (row.depth / row.travel) * 100);
                  return (
                    <div key={row.idx} className="flex items-center gap-3 text-[12.5px]">
                      <span
                        className={`w-[58px] shrink-0 font-semibold truncate ${
                          row.done ? 'text-ok' : 'text-ink'
                        }`}
                      >
                        {key?.shortLabel ?? `#${row.idx}`}
                      </span>
                      <div className="relative flex-1 h-2 rounded-full bg-track">
                        <div
                          className="h-full rounded-full"
                          style={{
                            width: `${pct.toFixed(1)}%`,
                            backgroundColor: row.done ? '#4ADE80' : accentHex,
                          }}
                        />
                        <div
                          className="absolute -top-0.5 h-3 w-[2px] bg-ink"
                          style={{ left: '92%' }}
                        />
                      </div>
                      <span className="w-[62px] text-right font-mono text-[12px] text-ink tabular-nums">
                        {row.depth.toFixed(2)} mm
                      </span>
                      <span className="w-[46px] text-right">
                        {row.done && (
                          <StatusPill tone="ok" dot={false}>
                            OK
                          </StatusPill>
                        )}
                      </span>
                    </div>
                  );
                })}
              </div>
            </>
          ) : (
            <>
              <CardTitle
                icon="switch"
                subtitle={
                  hasOnboardSwitchTypes
                    ? 'Match each key to the travel of its installed magnetic switch. Syncs to onboard memory on LeiifaMLv2 v2.10+ and saves in JSON backups.'
                    : 'Match each key to the travel of its installed magnetic switch. Saves in browser storage and in JSON backups.'
                }
                action={
                  <div className="flex flex-wrap items-center justify-end gap-1.5">
                    <StatusPill tone={hasOnboardSwitchTypes ? 'ok' : 'neutral'} dot={false}>
                      {hasOnboardSwitchTypes ? 'Synced onboard' : 'Browser local'}
                    </StatusPill>
                    <StatusPill tone={hasSelection ? 'accent' : 'neutral'} dot={false}>
                      {hasSelection
                        ? targets.length === KEY_COUNT
                          ? 'All 61 keys'
                          : `${targets.length} ${targets.length === 1 ? 'key' : 'keys'}`
                        : 'Select keys above'}
                    </StatusPill>
                  </div>
                }
              >
                Physical switch travel
              </CardTitle>

              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
                {SWITCH_TRAVEL_PRESETS.map((preset) => {
                  const active =
                    sharedTravel !== null &&
                    Math.abs(sharedTravel - preset.travelMm) < 0.02;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      disabled={!hasSelection}
                      onClick={() => handleAssignTravel(preset.travelMm, preset.id)}
                      className={`flex flex-col gap-1.5 rounded-xl border p-3 text-left transition-colors cursor-pointer disabled:opacity-45 ${
                        active
                          ? 'border-accent bg-panel-hi'
                          : 'border-line-subtle bg-field hover:border-line hover:bg-panel-hi/40'
                      }`}
                    >
                      <div className="flex items-center justify-between">
                        <span className="font-mono text-[15px] font-bold text-accent">
                          {preset.travelMm.toFixed(1)} mm
                        </span>
                        {active && (
                          <Icon name="check" size={14} className="text-accent" />
                        )}
                      </div>
                      <div className="text-[12.5px] font-semibold text-ink leading-snug">
                        {preset.name.replace(/\s*\([^)]*\)$/, '')}
                      </div>
                      <p className="text-[11px] text-muted leading-snug">
                        {preset.description}
                      </p>
                    </button>
                  );
                })}
              </div>
            </>
          )}
        </Card>

        {/* Right (2 cols): Guided Calibration Card (0xE8 / 0xE9) */}
        <Card className="lg:col-span-2 flex flex-col gap-3">
          <CardTitle
            icon="actuation"
            action={
              <div className="flex items-center gap-1.5">
                <StatusPill tone="accent" dot={false}>
                  Writes to memory
                </StatusPill>
                <HelpDot title="Resets and saves resting and bottom-out magnetic sensor range in onboard keyboard memory." />
              </div>
            }
          >
            Guided key calibration
          </CardTitle>

          {calibration?.active ? (
            <>
              <div className="font-mono text-[22px] font-bold text-ink tabular-nums">
                <span className={calAllDone ? 'text-ok' : 'text-accent'}>
                  {calAllDone
                    ? `All ${calTotalCount} keys ready`
                    : `${calDoneCount} / ${calTotalCount} keys`}
                </span>
              </div>
              <p className="text-[12.5px] text-body leading-relaxed">
                Press each highlighted key firmly to the bottom 1 or 2 times, then click{' '}
                <strong className="text-ink">Finish &amp; save</strong> to store the calibrated
                sensor range.
              </p>
              <div className="mt-auto flex items-center gap-2 pt-2">
                <Button
                  variant="primary"
                  icon="check"
                  className="flex-1"
                  onClick={handleFinishCalibration}
                >
                  {confirmIncompleteSave
                    ? `Save anyway (${calDoneCount}/${calTotalCount})`
                    : 'Finish & save'}
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => void cancelCalibration()}
                >
                  Cancel
                </Button>
              </div>
            </>
          ) : (
            <>
              <p className="text-[12.5px] text-body leading-relaxed">
                Measures each switch&apos;s resting and bottom-out magnetic range so swapped
                switches read accurate millimeter depth.
              </p>
              <div className="rounded-lg border border-line-subtle bg-field px-3 py-1">
                <SpecRow
                  label="Calibrated keys"
                  value={`${savedCount} / ${KEY_COUNT}`}
                  mono
                />
                <SpecRow
                  label="Flagged or unsaved"
                  value={`${flaggedKeys.length}`}
                  mono
                  last
                />
              </div>
              <div className="mt-auto flex flex-col gap-2 pt-1">
                {hasSelection && targets.length < KEY_COUNT ? (
                  <Button
                    variant="primary"
                    icon="switch"
                    onClick={() => void startCalibration(targets)}
                  >
                    Calibrate {targets.length} selected{' '}
                    {targets.length === 1 ? 'key' : 'keys'}
                  </Button>
                ) : flaggedKeys.length > 0 ? (
                  <Button
                    variant="primary"
                    icon="switch"
                    onClick={() => void startCalibration(flaggedKeys)}
                  >
                    Calibrate {flaggedKeys.length} flagged{' '}
                    {flaggedKeys.length === 1 ? 'key' : 'keys'}
                  </Button>
                ) : null}
                <Button
                  variant={
                    hasSelection && targets.length < KEY_COUNT
                      ? 'secondary'
                      : 'primary'
                  }
                  icon="keyboard"
                  onClick={() => void startCalibration()}
                >
                  Calibrate all 61 keys
                </Button>
              </div>
            </>
          )}
        </Card>
      </div>
    </div>
  );
}
export default SwitchesCalibrationView;
