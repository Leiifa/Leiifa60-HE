import { useMemo, useState } from 'react';
import { KEYS_61 } from '@/layout/keys61';
import {
  HYPER_TACHYON_PRESETS,
  PERF_MAX_PRIORITY_KEYS,
  displayMmFor,
  estimateHyperTachyonRates,
  mmToDistFor,
  sanitizePriorityKeys,
} from '@/hid';
import { HELP_POPOVERS } from '@/data/helpContent';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from './Keyboard61';
import {
  Button,
  CapsLabel,
  Card,
  HelpDot,
  InfoBox,
  SpecRow,
  StatusPill,
  Switch,
} from './ui';

const ALPHA_INDICES: readonly number[] = [
  15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
  29, 30, 31, 32, 33, 34, 35, 36, 37,
  42, 43, 44, 45, 46, 47, 48,
];

const MODIFIER_INDICES: readonly number[] = [
  0, 13, 14, 28, 40, 41, 52, 53, 54, 55, 56, 57, 58, 59, 60,
];

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function round05(v: number): number {
  return Math.round(v * 20) / 20;
}

export function ActuationView() {
  const {
    source,
    draft,
    dirtyKeys,
    mutateDraft,
    selectedKeys,
    selectedKeyIndex,
    handleKeyClick,
    setKeySelected,
    setSelectedKeys,
    selectAllKeys,
    selectWasdKeys,
    clearKeySelection,
    localPrefs,
    getTravelMm,
    boardFinish,
    accentHex,
    demoKeyPressStart,
    demoKeyPressEnd,
    setActiveTab,
    addToast,
  } = useStudio();
  const { depthsMm } = useTelemetry();

  const isDemo = source === 'demo';
  const [splitRt, setSplitRt] = useState(false);
  const [pickingPriorityKeys, setPickingPriorityKeys] = useState(false);

  const targets = useMemo(
    () => Array.from(selectedKeys).sort((a, b) => a - b),
    [selectedKeys],
  );
  const hasSelection = targets.length > 0;
  const sampleIdx = targets[0] ?? selectedKeyIndex;
  const sampleTravel = getTravelMm(sampleIdx);

  const perfConfig = draft?.perfConfig ?? null;
  const priorityKeySet = useMemo(
    () => new Set(perfConfig?.priorityKeys ?? []),
    [perfConfig?.priorityKeys],
  );

  const keyMeta = useMemo<readonly (KeyVisualMeta | undefined)[]>(() => {
    if (!draft) return [];
    return KEYS_61.map((k) => {
      const a = draft.actuation[k.index];
      const travel = getTravelMm(k.index);
      const actMm = displayMmFor(a.actuationPoint, travel);
      const rtDown = a.rtDown > 0 ? displayMmFor(a.rtDown, travel) : 0;
      const rtUp = a.rtUp > 0 ? displayMmFor(a.rtUp, travel) : 0;
      const isPriority = priorityKeySet.has(k.index);
      const showPriorityHighlight =
        isPriority && (pickingPriorityKeys || Boolean(perfConfig?.hyperTachyon));
      return {
        actuationMm: actMm,
        rtDownMm: rtDown,
        rtUpMm: rtUp,
        continuousRt: a.continuous,
        highlighted: showPriorityHighlight,
        tintColor: showPriorityHighlight ? '#14B8A6' : undefined,
        advBadge:
          showPriorityHighlight && (pickingPriorityKeys || rtDown === 0)
            ? 'HT'
            : rtDown > 0
              ? a.continuous
                ? 'CRT'
                : 'RT'
              : undefined,
      };
    });
  }, [draft, getTravelMm, perfConfig?.hyperTachyon, pickingPriorityKeys, priorityKeySet]);

  // Focus key for the vertical live depth meter: deepest actively pressed key,
  // falling back to the selected key only when user has an explicit selection.
  const activeDepthKeyIdx = useMemo<number | null>(() => {
    let best: number | null = null;
    let bestD = 0.05;
    for (let i = 0; i < KEYS_61.length; i++) {
      const d = depthsMm[i] ?? 0;
      if (d > bestD) {
        bestD = d;
        best = i;
      }
    }
    if (best !== null) return best;
    return targets.length > 0 ? targets[0] : null;
  }, [depthsMm, targets]);

  if (!draft) {
    return (
      <InfoBox tone="neutral" icon="info" title="LeiifaMLv2 mode required">
        Connect MAD60 HE V2 running LeiifaMLv2 to edit per-key actuation and Rapid Trigger
        settings.
      </InfoBox>
    );
  }

  const minTravel = hasSelection
    ? Math.min(...targets.map((k) => getTravelMm(k)))
    : sampleTravel;
  const actValues = targets.map((k) =>
    displayMmFor(draft.actuation[k].actuationPoint, getTravelMm(k)),
  );
  const actMixed =
    actValues.length > 1 &&
    actValues.some((v) => Math.abs(v - actValues[0]) > 0.015);
  const actMm =
    actValues[0] ??
    displayMmFor(draft.actuation[sampleIdx].actuationPoint, sampleTravel);

  const rtEnabledCount = targets.filter((k) => draft.actuation[k].rtDown > 0).length;
  const rtAllOn = hasSelection && rtEnabledCount === targets.length;
  const rtAnyOn = hasSelection && rtEnabledCount > 0;
  const crtAnyOn =
    rtAnyOn &&
    targets.some((k) => draft.actuation[k].rtDown > 0 && draft.actuation[k].continuous);

  const rtDownSample =
    targets.find((k) => draft.actuation[k].rtDown > 0) ?? sampleIdx;
  const rtDownMm =
    draft.actuation[rtDownSample].rtDown > 0
      ? displayMmFor(draft.actuation[rtDownSample].rtDown, getTravelMm(rtDownSample))
      : 0.15;
  const rtUpMm =
    draft.actuation[rtDownSample].rtUp > 0
      ? displayMmFor(draft.actuation[rtDownSample].rtUp, getTravelMm(rtDownSample))
      : rtDownMm;
  const isEffectiveSplit = splitRt || Math.abs(rtUpMm - rtDownMm) > 0.015;

  const setActuationForTargets = (nextMm: number, merge = false) => {
    if (!hasSelection) return;
    const clamped = round05(clamp(nextMm, 0.1, minTravel));
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          d.actuation[k].actuationPoint = mmToDistFor(clamp(clamped, 0.1, t), t);
        }
      },
      `Set actuation ${clamped.toFixed(2)} mm (${targets.length} key${targets.length === 1 ? '' : 's'})`,
      { mergeIntoLast: merge },
    );
  };

  const toggleRtForTargets = () => {
    if (!hasSelection) return;
    const enable = !rtAllOn;
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          if (enable) {
            const def = mmToDistFor(0.15, t);
            const cur = d.actuation[k].rtDown > 0 ? d.actuation[k].rtDown : def;
            d.actuation[k].rtDown = cur;
            d.actuation[k].rtUp = d.actuation[k].rtUp > 0 ? d.actuation[k].rtUp : cur;
          } else {
            d.actuation[k].rtDown = 0;
            d.actuation[k].rtUp = 0;
            d.actuation[k].continuous = false;
          }
        }
      },
      enable
        ? `Enable Rapid Trigger (${targets.length} keys)`
        : `Disable Rapid Trigger (${targets.length} keys)`,
    );
  };

  const setRtDownForTargets = (nextMm: number, merge = false) => {
    if (!hasSelection) return;
    const clamped = round05(clamp(nextMm, 0.05, 2.0));
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          const dist = Math.max(1, mmToDistFor(clamped, t));
          d.actuation[k].rtDown = dist;
          if (!isEffectiveSplit) {
            d.actuation[k].rtUp = dist;
          } else if (d.actuation[k].rtUp === 0) {
            d.actuation[k].rtUp = dist;
          }
        }
      },
      `Set RT press ${clamped.toFixed(2)} mm`,
      { mergeIntoLast: merge },
    );
  };

  const setRtUpForTargets = (nextMm: number, merge = false) => {
    if (!hasSelection) return;
    const clamped = round05(clamp(nextMm, 0.05, 2.0));
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          const dist = Math.max(1, mmToDistFor(clamped, t));
          if (d.actuation[k].rtDown === 0) {
            d.actuation[k].rtDown = dist;
          }
          d.actuation[k].rtUp = dist;
        }
      },
      `Set RT release ${clamped.toFixed(2)} mm`,
      { mergeIntoLast: merge },
    );
  };

  const toggleSplitRt = () => {
    const next = !isEffectiveSplit;
    setSplitRt(next);
    if (!next && hasSelection && rtAnyOn) {
      mutateDraft((d) => {
        for (const k of targets) {
          if (d.actuation[k].rtDown > 0) {
            d.actuation[k].rtUp = d.actuation[k].rtDown;
          }
        }
      }, 'Unify RT press & release sensitivity');
    }
  };

  const toggleCrtForTargets = () => {
    if (!hasSelection) return;
    const enable = !crtAnyOn;
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          if (enable && d.actuation[k].rtDown === 0) {
            const def = mmToDistFor(0.15, t);
            d.actuation[k].rtDown = def;
            d.actuation[k].rtUp = def;
          }
          d.actuation[k].continuous = enable;
        }
      },
      enable ? 'Enable Continuous Rapid Trigger' : 'Disable Continuous Rapid Trigger',
    );
  };

  const meterKey = activeDepthKeyIdx !== null ? KEYS_61[activeDepthKeyIdx] ?? null : null;
  const meterTravel = meterKey ? getTravelMm(meterKey.index) : 3.5;
  const meterDepth = meterKey ? (depthsMm[meterKey.index] ?? 0) : 0;
  const meterAct = meterKey
    ? displayMmFor(draft.actuation[meterKey.index].actuationPoint, meterTravel)
    : null;
  const meterActuated = meterAct !== null && meterDepth >= meterAct && meterDepth > 0.04;

  const tachyonOn = Boolean(draft.rgb?.tachyonMode);
  const antiTouchOn = Boolean(perfConfig?.antiTouch);
  const hyperTachyonOn = Boolean(perfConfig?.hyperTachyon);
  const priorityKeys = perfConfig?.priorityKeys ?? [];
  const hyperRates = estimateHyperTachyonRates(priorityKeys.length);

  const toggleAntiTouch = () => {
    if (!perfConfig) return;
    const next = !perfConfig.antiTouch;
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.antiTouch = next;
    }, `False-touch prevention ${next ? 'ON' : 'OFF'}`);
  };

  const toggleHyperTachyon = () => {
    if (!perfConfig) return;
    const next = !perfConfig.hyperTachyon;
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.hyperTachyon = next;
    }, `Hyper-Tachyon priority scan ${next ? 'ON' : 'OFF'}`);
  };

  const setPriorityKeys = (nextKeys: readonly number[], label: string) => {
    if (!perfConfig) return;
    const sanitized = sanitizePriorityKeys(nextKeys);
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.priorityKeys = sanitized;
    }, label);
  };

  const togglePriorityKey = (keyIdx: number) => {
    if (!perfConfig) return;
    const cur = sanitizePriorityKeys(perfConfig.priorityKeys);
    if (cur.includes(keyIdx)) {
      setPriorityKeys(
        cur.filter((k) => k !== keyIdx),
        `Remove priority key ${KEYS_61[keyIdx]?.shortLabel ?? keyIdx}`,
      );
      return;
    }
    if (cur.length >= PERF_MAX_PRIORITY_KEYS) {
      addToast(
        'warn',
        `Maximum ${PERF_MAX_PRIORITY_KEYS} priority keys`,
        'Remove a key first to add another to Hyper-Tachyon.',
      );
      return;
    }
    setPriorityKeys(
      [...cur, keyIdx],
      `Add priority key ${KEYS_61[keyIdx]?.shortLabel ?? keyIdx}`,
    );
  };

  const enableTachyonMode = () => {
    mutateDraft((d) => {
      if (!d.rgb) return;
      d.rgb.tachyonMode = true;
      d.rgb.presetId = 0xff;
    }, 'Enable Tachyon Mode');
  };

  const presetMatches = (presetKeys: readonly number[]) => {
    const sorted = sanitizePriorityKeys(presetKeys);
    return (
      priorityKeys.length === sorted.length &&
      priorityKeys.every((k, i) => k === sorted[i])
    );
  };

  return (
    <div className="flex flex-col gap-4 w-full">
      {/* 1. Floating Keyboard61 directly on #0D0F13 canvas (ZERO outer card) */}
      <div className="mx-auto w-full max-w-[880px]">
        <Keyboard61
          mode="actuation"
          finish={boardFinish}
          accentHex={accentHex}
          depthsMm={depthsMm}
          perKeyTravelMm={localPrefs.switchTravelMm}
          keyMeta={keyMeta}
          layer0Keymap={draft.keymaps[0]}
          selectedKeys={pickingPriorityKeys ? priorityKeySet : selectedKeys}
          dirtyKeys={dirtyKeys}
          onKeyClick={
            pickingPriorityKeys && perfConfig
              ? (idx) => togglePriorityKey(idx)
              : handleKeyClick
          }
          onKeyDragSelect={pickingPriorityKeys ? undefined : setKeySelected}
          onKeyPressStart={isDemo ? demoKeyPressStart : undefined}
          onKeyPressEnd={isDemo ? demoKeyPressEnd : undefined}
        />
      </div>

      {/* 2. Exact Desktop Single-Line Section Action Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-line-subtle bg-[#12161E] px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-3 min-w-0">
          <span className="font-display text-[14px] font-semibold text-ink whitespace-nowrap">
            Actuation &amp; Rapid Trigger
          </span>
          <span className="h-4 w-px bg-[#232938]" aria-hidden="true" />
          <span className="text-[12.5px] text-muted truncate">
            {pickingPriorityKeys
              ? `Picking Hyper-Tachyon keys (${priorityKeys.length}/${PERF_MAX_PRIORITY_KEYS}) — click any key above to toggle.`
              : 'Click or drag keys above to toggle. Shift+Click selects a range.'}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
          {pickingPriorityKeys ? (
            <Button
              size="sm"
              variant="primary"
              onClick={() => setPickingPriorityKeys(false)}
            >
              Done picking
            </Button>
          ) : (
            <>
              <button
                type="button"
                onClick={selectWasdKeys}
                className="rounded-md px-2.5 py-1 font-medium text-body hover:bg-[#1C222E] hover:text-ink cursor-pointer"
              >
                WASD
              </button>
              <button
                type="button"
                onClick={() => setSelectedKeys(ALPHA_INDICES)}
                className="rounded-md px-2.5 py-1 font-medium text-body hover:bg-[#1C222E] hover:text-ink cursor-pointer"
              >
                Alphas
              </button>
              <button
                type="button"
                onClick={() => setSelectedKeys(MODIFIER_INDICES)}
                className="rounded-md px-2.5 py-1 font-medium text-body hover:bg-[#1C222E] hover:text-ink cursor-pointer"
              >
                Modifiers
              </button>
              <span className="mx-1 h-4 w-px bg-[#232938]" aria-hidden="true" />
              <button
                type="button"
                onClick={selectAllKeys}
                className="rounded-md px-2.5 py-1 font-medium text-body hover:bg-[#1C222E] hover:text-ink cursor-pointer"
              >
                All
              </button>
              <button
                type="button"
                onClick={clearKeySelection}
                className="rounded-md px-2.5 py-1 font-medium text-muted hover:bg-[#1C222E] hover:text-ink cursor-pointer"
              >
                Clear
              </button>
            </>
          )}
        </div>
      </div>

      {/* 3. Clean 3-Column Card Grid: Set Actuation Point | Rapid Trigger | Visual Feedback */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        {/* Set Actuation Point */}
        <Card className="flex flex-col gap-4">
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-display text-[14.5px] font-semibold text-ink">
              Actuation point
            </h2>
            <span className="rounded-full border border-line bg-field px-2.5 py-0.5 font-mono text-[11px] text-muted">
              {!hasSelection ? 'No keys selected' : `${targets.length} selected`}
            </span>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Set how far a key must travel before it registers a press.
          </p>

          <div className={`flex flex-col gap-2.5 ${!hasSelection ? 'opacity-45' : ''}`}>
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                variant="secondary"
                aria-label="Decrease actuation point by 0.05 mm"
                disabled={!hasSelection || actMm <= 0.1}
                onClick={() => setActuationForTargets(actMm - 0.05)}
              >
                −0.05
              </Button>
              <input
                type="range"
                min={0.1}
                max={minTravel}
                step={0.05}
                value={clamp(actMm, 0.1, minTravel)}
                disabled={!hasSelection}
                onChange={(e) => setActuationForTargets(Number(e.target.value), true)}
                aria-label="Actuation point in millimeters"
                className="flex-1 cursor-pointer"
              />
              <Button
                size="sm"
                variant="secondary"
                aria-label="Increase actuation point by 0.05 mm"
                disabled={!hasSelection || actMm >= minTravel}
                onClick={() => setActuationForTargets(actMm + 0.05)}
              >
                +0.05
              </Button>
            </div>
            <div className="flex items-center justify-between font-mono text-[11px] text-muted">
              <span>0.10 mm</span>
              <span className="text-[14px] font-bold text-accent tabular-nums">
                {!hasSelection ? '-' : actMixed ? 'Mixed' : `${actMm.toFixed(2)} mm`}
              </span>
              <span>{minTravel.toFixed(2)} mm</span>
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <CapsLabel>Quick stops</CapsLabel>
            <div className="flex flex-wrap gap-1.5">
              {[0.1, 0.3, 0.4, 0.8, 1.2, 1.6, 2.2].map((v) => {
                if (v > minTravel) return null;
                const active = hasSelection && !actMixed && Math.abs(actMm - v) < 0.02;
                return (
                  <button
                    key={v}
                    type="button"
                    disabled={!hasSelection}
                    onClick={() => setActuationForTargets(v)}
                    className={`rounded-md border px-2.5 py-1 font-mono text-[11.5px] cursor-pointer disabled:opacity-40 ${
                      active
                        ? 'border-accent bg-accent text-on-accent font-semibold'
                        : 'border-line bg-field text-muted hover:text-ink'
                    }`}
                  >
                    {v.toFixed(2)}
                  </button>
                );
              })}
            </div>
          </div>

          <p className="mt-auto border-t border-line-subtle pt-3 text-[11.5px] text-muted">
            LeiifaMLv2 scans all 61 key sensors at 8,028 Hz across full switch travel.
          </p>
        </Card>

        {/* Rapid Trigger + Continuous RT */}
        <Card className="flex flex-col gap-4">
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-display text-[14.5px] font-semibold text-ink">
              Rapid Trigger
            </h2>
            <Switch
              label="Enable Rapid Trigger for selected keys"
              checked={rtAllOn}
              disabled={!hasSelection}
              onChange={() => toggleRtForTargets()}
            />
          </div>

          <div className="flex items-center justify-between gap-2">
            <span className="text-[12.5px] font-medium text-body">
              Split press / release
            </span>
            <Switch
              label="Split Rapid Trigger press and release sensitivity"
              checked={isEffectiveSplit && rtAnyOn}
              disabled={!rtAnyOn}
              onChange={() => toggleSplitRt()}
            />
          </div>

          <div className={`flex flex-col gap-2 ${!rtAnyOn ? 'opacity-45' : ''}`}>
            <div className="flex items-center justify-between">
              <CapsLabel>
                {isEffectiveSplit ? 'Press (Down)' : 'Sensitivity'}
              </CapsLabel>
              <span className="font-mono text-[12.5px] font-semibold text-ink tabular-nums">
                {rtDownMm.toFixed(2)} mm
              </span>
            </div>
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                variant="secondary"
                aria-label="Decrease Rapid Trigger press sensitivity"
                disabled={!rtAnyOn || rtDownMm <= 0.05}
                onClick={() => setRtDownForTargets(rtDownMm - 0.05)}
              >
                −
              </Button>
              <input
                type="range"
                min={0.05}
                max={2.0}
                step={0.05}
                value={clamp(rtDownMm, 0.05, 2.0)}
                disabled={!rtAnyOn}
                onChange={(e) => setRtDownForTargets(Number(e.target.value), true)}
                aria-label="Rapid trigger press sensitivity"
                className="flex-1 cursor-pointer"
              />
              <Button
                size="sm"
                variant="secondary"
                aria-label="Increase Rapid Trigger press sensitivity"
                disabled={!rtAnyOn || rtDownMm >= 2.0}
                onClick={() => setRtDownForTargets(rtDownMm + 0.05)}
              >
                +
              </Button>
            </div>
          </div>

          {isEffectiveSplit && (
            <div className={`flex flex-col gap-2 ${!rtAnyOn ? 'opacity-45' : ''}`}>
              <div className="flex items-center justify-between">
                <CapsLabel>Release (Up)</CapsLabel>
                <span className="font-mono text-[12.5px] font-semibold text-ink tabular-nums">
                  {rtUpMm.toFixed(2)} mm
                </span>
              </div>
              <div className="flex items-center gap-2">
                <Button
                  size="sm"
                  variant="secondary"
                  aria-label="Decrease Rapid Trigger release sensitivity"
                  disabled={!rtAnyOn || rtUpMm <= 0.05}
                  onClick={() => setRtUpForTargets(rtUpMm - 0.05)}
                >
                  −
                </Button>
                <input
                  type="range"
                  min={0.05}
                  max={2.0}
                  step={0.05}
                  value={clamp(rtUpMm, 0.05, 2.0)}
                  disabled={!rtAnyOn}
                  onChange={(e) => setRtUpForTargets(Number(e.target.value), true)}
                  aria-label="Rapid trigger release sensitivity"
                  className="flex-1 cursor-pointer"
                />
                <Button
                  size="sm"
                  variant="secondary"
                  aria-label="Increase Rapid Trigger release sensitivity"
                  disabled={!rtAnyOn || rtUpMm >= 2.0}
                  onClick={() => setRtUpForTargets(rtUpMm + 0.05)}
                >
                  +
                </Button>
              </div>
            </div>
          )}

          {/* Continuous Rapid Trigger footer row */}
          <div className="mt-auto flex items-center justify-between gap-3 border-t border-line-subtle pt-3">
            <div>
              <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-ink">
                <span className="h-2 w-2 rounded-full bg-[#14B8A6]" />
                Continuous RT
              </div>
              <div className="text-[11.5px] text-muted">
                Stays active until full 0.00 mm release
              </div>
            </div>
            <Switch
              tone="teal"
              label="Enable Continuous Rapid Trigger for selected keys"
              checked={crtAnyOn}
              disabled={!hasSelection}
              onChange={() => toggleCrtForTargets()}
            />
          </div>
        </Card>

        {/* Live Depth Meter */}
        <Card className="flex flex-col gap-3">
          <h2 className="font-display text-[14.5px] font-semibold text-ink">
            Live depth meter
          </h2>

          <p className="text-[12.5px] text-muted">
            Press any key on your keyboard to compare live depth against its actuation line.
          </p>

          <div className="flex flex-1 items-center justify-center gap-6 py-2">
            <div className="flex items-center gap-3">
              <div className="flex h-[170px] flex-col justify-between text-right font-mono text-[10.5px] text-muted">
                <span>0.00 mm</span>
                <span>{(meterTravel / 2).toFixed(2)} mm</span>
                <span>{meterTravel.toFixed(2)} mm</span>
              </div>

              <div className="relative h-[170px] w-10 rounded-xl border border-line bg-field p-1 overflow-hidden">
                <div
                  className="w-full rounded-lg transition-[height] duration-75"
                  style={{
                    height: `${Math.min(100, (meterDepth / meterTravel) * 100)}%`,
                    backgroundColor: meterActuated ? accentHex : '#64748B',
                  }}
                />
                {meterAct !== null && (
                  <div
                    className="absolute left-0 right-0 h-[2.5px] bg-ink"
                    style={{
                      top: `${Math.min(98, (meterAct / meterTravel) * 100)}%`,
                    }}
                    title={`Actuation: ${meterAct.toFixed(2)} mm`}
                  />
                )}
              </div>
            </div>

            <div className="flex flex-col gap-1 min-w-[116px]">
              <CapsLabel>{meterKey ? `Key ${meterKey.label}` : 'Press any key'}</CapsLabel>
              <div className="font-mono text-[22px] font-bold text-ink tabular-nums leading-tight">
                {meterDepth.toFixed(2)}
                <span className="ml-1 text-[11.5px] font-normal text-muted">
                  mm
                </span>
              </div>
              <SpecRow
                label="Threshold"
                value={meterAct !== null ? `${meterAct.toFixed(2)} mm` : '-'}
                mono
              />
              <SpecRow
                label="Travel"
                value={meterKey ? `${meterTravel.toFixed(1)} mm` : '-'}
                mono
                last
              />
            </div>
          </div>
        </Card>
      </div>

      {/* 4. LeiifaMLv2 v2.14 Performance Tuning: False-Touch Prevention & Hyper-Tachyon Priority Keys */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* Anti-Accidental-Touch (False-Touch Prevention) */}
        <Card className="flex flex-col gap-3.5">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <h2 className="font-display text-[14.5px] font-semibold text-ink truncate">
                False-touch prevention
              </h2>
              <HelpDot title={HELP_POPOVERS.antiTouch.paragraphs.join(' ')} />
            </div>
            <div className="flex items-center gap-2.5 shrink-0">
              {perfConfig ? (
                <StatusPill tone={antiTouchOn ? 'ok' : 'neutral'} dot={false}>
                  {antiTouchOn ? 'Rest shield' : '0.10 mm'}
                </StatusPill>
              ) : (
                <StatusPill tone="warn" dot={false}>
                  v2.14+
                </StatusPill>
              )}
              <Switch
                label="Enable false-touch prevention rest shield"
                checked={antiTouchOn}
                disabled={!perfConfig}
                onChange={() => toggleAntiTouch()}
              />
            </div>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            {antiTouchOn
              ? 'Smooth top rest shield (~0.15–0.18 mm) is active so resting heavy fingers or casual typing will not misfire.'
              : 'OFF keeps a smooth, true 0.10 mm gaming response with zero deadzone cliff.'}
          </p>

          {!perfConfig ? (
            <InfoBox tone="warn" icon="warning" title="Requires LeiifaMLv2 v2.14+">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span>
                  Update your keyboard in Firmware Hub to enable False-Touch Prevention and
                  Hyper-Tachyon priority scanning.
                </span>
                <Button
                  size="sm"
                  variant="primary"
                  onClick={() => setActiveTab('firmware')}
                >
                  Open Firmware Hub
                </Button>
              </div>
            </InfoBox>
          ) : (
            <div className="mt-auto border-t border-line-subtle pt-1">
              <SpecRow
                label="Top response"
                value={antiTouchOn ? 'Smooth shield (~0.15–0.18 mm)' : 'True 0.10 mm (zero cliff)'}
              />
              <SpecRow
                label="Best for"
                value={antiTouchOn ? 'Heavy fingers & casual typing' : 'Competitive FPS & osu!'}
                last
              />
            </div>
          )}
        </Card>

        {/* Hyper-Tachyon Priority Keys (12-21 kHz) */}
        <Card className="flex flex-col gap-3.5" highlight={Boolean(perfConfig && hyperTachyonOn && tachyonOn)}>
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <h2 className="font-display text-[14.5px] font-semibold text-ink truncate">
                Hyper-Tachyon priority keys
              </h2>
              <HelpDot title={HELP_POPOVERS.hyperTachyon.paragraphs.join(' ')} />
            </div>
            <div className="flex items-center gap-2.5 shrink-0">
              {perfConfig ? (
                <StatusPill
                  tone={
                    hyperTachyonOn && tachyonOn && priorityKeys.length > 0
                      ? 'ok'
                      : hyperTachyonOn
                        ? 'accent'
                        : 'neutral'
                  }
                  dot={hyperTachyonOn && tachyonOn && priorityKeys.length > 0}
                  className="font-mono"
                >
                  {hyperTachyonOn && priorityKeys.length > 0
                    ? tachyonOn
                      ? `~${hyperRates.priorityKhz} kHz`
                      : 'Standby'
                    : 'Off'}
                </StatusPill>
              ) : (
                <StatusPill tone="warn" dot={false}>
                  v2.14+
                </StatusPill>
              )}
              <Switch
                tone="teal"
                label="Enable Hyper-Tachyon priority key scanning"
                checked={hyperTachyonOn}
                disabled={!perfConfig}
                onChange={() => toggleHyperTachyon()}
              />
            </div>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Activates automatically when Tachyon Mode is ON — keeping Static RGB lit for dark rooms
            — and scans chosen keys at ~12–21 kHz while other keys stay on the background sweep (~4.55 kHz full-board).
          </p>

          {!perfConfig ? (
            <InfoBox tone="warn" icon="warning" title="Requires LeiifaMLv2 v2.14+">
              Update in Firmware Hub to boost up to 8 priority keys to 12–21 kHz while in Tachyon
              Mode.
            </InfoBox>
          ) : (
            <>
              {hyperTachyonOn && !tachyonOn && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-warn-border bg-warn-bg px-3 py-2 text-[12px]">
                  <span className="text-ink">
                    Tachyon Mode is currently <strong className="font-semibold">OFF</strong>. Turn
                    it on to activate ~{hyperRates.priorityKhz} kHz scanning.
                  </span>
                  <Button size="sm" variant="primary" onClick={enableTachyonMode}>
                    Turn on Tachyon
                  </Button>
                </div>
              )}

              {/* 1-Click Presets */}
              <div className="flex flex-col gap-1.5">
                <div className="flex items-center justify-between gap-2">
                  <CapsLabel>Quick presets</CapsLabel>
                  <span className="font-mono text-[11px] text-muted tabular-nums">
                    {priorityKeys.length} / {PERF_MAX_PRIORITY_KEYS} keys
                  </span>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {HYPER_TACHYON_PRESETS.map((preset) => {
                    const active = presetMatches(preset.keys);
                    return (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={() =>
                          setPriorityKeys(
                            preset.keys,
                            `Set Hyper-Tachyon preset: ${preset.label}`,
                          )
                        }
                        className={`rounded-md border px-2.5 py-1 font-mono text-[11.5px] cursor-pointer transition-colors ${
                          active
                            ? 'border-[#14B8A6] bg-[#14B8A6] text-[#0D0F13] font-semibold'
                            : 'border-line bg-field text-body hover:border-[#343E52] hover:text-ink'
                        }`}
                      >
                        {preset.label}
                      </button>
                    );
                  })}
                  <button
                    type="button"
                    disabled={priorityKeys.length === 0}
                    onClick={() =>
                      setPriorityKeys([], 'Clear Hyper-Tachyon priority keys')
                    }
                    className="rounded-md border border-line bg-field px-2.5 py-1 text-[11.5px] font-medium text-muted hover:text-ink cursor-pointer disabled:opacity-40 disabled:cursor-default"
                  >
                    Clear
                  </button>
                </div>
              </div>

              {/* Selected Key Badges + Interactive Picker Toggle */}
              <div className="flex flex-col gap-2 border-t border-line-subtle pt-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5 min-h-[26px]">
                    {priorityKeys.length === 0 ? (
                      <span className="text-[12px] text-muted">
                        No priority keys selected — pick up to {PERF_MAX_PRIORITY_KEYS} keys.
                      </span>
                    ) : (
                      priorityKeys.map((kIdx) => (
                        <button
                          key={kIdx}
                          type="button"
                          onClick={() => togglePriorityKey(kIdx)}
                          title={`Remove ${KEYS_61[kIdx]?.label ?? kIdx}`}
                          className="inline-flex items-center gap-1 rounded-md border border-[#14B8A6]/45 bg-[#14B8A6]/12 px-2 py-0.5 font-mono text-[11px] font-semibold text-ink hover:bg-[#14B8A6]/22 cursor-pointer"
                        >
                          <span>{KEYS_61[kIdx]?.shortLabel ?? kIdx}</span>
                          <span className="text-muted">×</span>
                        </button>
                      ))
                    )}
                  </div>
                  <Button
                    size="sm"
                    variant={pickingPriorityKeys ? 'primary' : 'secondary'}
                    onClick={() => setPickingPriorityKeys((v) => !v)}
                  >
                    {pickingPriorityKeys ? 'Done picking' : 'Pick keys'}
                  </Button>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-muted tabular-nums">
                  <span>
                    Priority:{' '}
                    <strong className="text-ink">
                      {priorityKeys.length > 0 ? `~${hyperRates.priorityKhz} kHz` : '—'}
                    </strong>
                  </span>
                  <span>
                    Other keys:{' '}
                    <strong className="text-ink">
                      {priorityKeys.length > 0 ? `~${hyperRates.otherKhz.toFixed(1)} kHz` : '4.55 kHz'}
                    </strong>
                  </span>
                </div>
              </div>
            </>
          )}
        </Card>
      </div>
    </div>
  );
}
export default ActuationView;
