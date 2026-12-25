import { useMemo, useState } from 'react';
import { KEYS_61 } from '@/layout/keys61';
import {
  HYPER_TACHYON_PRESETS,
  PERF_MAX_PRIORITY_KEYS,
  PERF_MAX_PRIORITY_MUXES,
  actuationHdToLegacy,
  canAddPriorityKey,
  countPriorityMuxes,
  estimateHyperTachyonRates,
  getKeyActuationMm,
  getKeyRtDownMm,
  getKeyRtUpMm,
  isKeyRtContinuous,
  isKeyRtEnabled,
  mmToDistFor,
  mmToFiveUm,
  sanitizePriorityKeys,
  supportsActuationHd,
  supportsTournamentSafe,
  trimPriorityKeysToMaxMuxes,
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

function round01(v: number): number {
  return Math.round(v * 100) / 100;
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
      const travel = getTravelMm(k.index);
      const actMm = getKeyActuationMm(draft, k.index, travel);
      const rtOn = isKeyRtEnabled(draft, k.index);
      const rtDown = rtOn ? getKeyRtDownMm(draft, k.index, travel) : 0;
      const rtUp = rtOn ? getKeyRtUpMm(draft, k.index, travel) : 0;
      const crt = isKeyRtContinuous(draft, k.index);
      const isPriority = priorityKeySet.has(k.index);
      return {
        actuationMm: actMm,
        rtDownMm: rtDown,
        rtUpMm: rtUp,
        continuousRt: crt,
        highlighted: isPriority,
        tintColor: isPriority ? (perfConfig?.hyperTachyon ? '#22C55E' : undefined) : undefined,
        advBadge: isPriority
          ? 'T2'
          : rtOn
            ? crt
              ? 'CRT'
              : 'RT'
            : undefined,
      };
    });
  }, [draft, getTravelMm, perfConfig?.hyperTachyon, priorityKeySet]);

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

  const isHd = supportsActuationHd(draft);
  const stepMm = isHd ? 0.01 : 0.05;
  const minRtMm = isHd ? 0.01 : 0.05;
  const snapStep = isHd ? round01 : round05;

  const minTravel = hasSelection
    ? Math.min(...targets.map((k) => getTravelMm(k)))
    : sampleTravel;
  const actValues = targets.map((k) => getKeyActuationMm(draft, k, getTravelMm(k)));
  const actMixed =
    actValues.length > 1 &&
    actValues.some((v) => Math.abs(v - actValues[0]) > 0.005);
  const actMm = actValues[0] ?? getKeyActuationMm(draft, sampleIdx, sampleTravel);

  const rtEnabledCount = targets.filter((k) => isKeyRtEnabled(draft, k)).length;
  const rtAllOn = hasSelection && rtEnabledCount === targets.length;
  const rtAnyOn = hasSelection && rtEnabledCount > 0;
  const crtAnyOn =
    rtAnyOn &&
    targets.some((k) => isKeyRtEnabled(draft, k) && isKeyRtContinuous(draft, k));

  const rtDownSample = targets.find((k) => isKeyRtEnabled(draft, k)) ?? sampleIdx;
  const rtDownMm = isKeyRtEnabled(draft, rtDownSample)
    ? getKeyRtDownMm(draft, rtDownSample, getTravelMm(rtDownSample))
    : 0.1;
  const rtUpMm = isKeyRtEnabled(draft, rtDownSample)
    ? getKeyRtUpMm(draft, rtDownSample, getTravelMm(rtDownSample))
    : rtDownMm;
  const isEffectiveSplit = splitRt || Math.abs(rtUpMm - rtDownMm) > 0.005;
  const isUltraFineRt =
    rtAnyOn && (rtDownMm < 0.05 || (isEffectiveSplit && rtUpMm < 0.05));

  const setActuationForTargets = (nextMm: number, merge = false) => {
    if (!hasSelection || !Number.isFinite(nextMm)) return;
    const clamped = snapStep(clamp(nextMm, 0.1, minTravel));
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          const mm = clamp(clamped, 0.1, t);
          if (d.actuationHd) {
            d.actuationHd[k].act5um = Math.max(2, mmToFiveUm(mm, t));
            d.actuation[k] = actuationHdToLegacy(d.actuationHd[k], t);
          } else {
            d.actuation[k].actuationPoint = mmToDistFor(mm, t);
          }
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
          if (d.actuationHd) {
            if (enable) {
              const def5 = Math.max(1, mmToFiveUm(0.1, t));
              const cur = d.actuationHd[k].rtDown5um > 0 ? d.actuationHd[k].rtDown5um : def5;
              d.actuationHd[k].rtDown5um = cur;
              d.actuationHd[k].rtUp5um =
                d.actuationHd[k].rtUp5um > 0 ? d.actuationHd[k].rtUp5um : cur;
            } else {
              d.actuationHd[k].rtDown5um = 0;
              d.actuationHd[k].rtUp5um = 0;
              d.actuationHd[k].continuous = false;
            }
            d.actuation[k] = actuationHdToLegacy(d.actuationHd[k], t);
          } else if (enable) {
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
    if (!hasSelection || !Number.isFinite(nextMm)) return;
    const clamped = snapStep(clamp(nextMm, minRtMm, 2.0));
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          if (d.actuationHd) {
            const u5 = Math.max(1, mmToFiveUm(clamped, t));
            d.actuationHd[k].rtDown5um = u5;
            if (!isEffectiveSplit || d.actuationHd[k].rtUp5um === 0) {
              d.actuationHd[k].rtUp5um = u5;
            }
            d.actuation[k] = actuationHdToLegacy(d.actuationHd[k], t);
          } else {
            const dist = Math.max(1, mmToDistFor(clamped, t));
            d.actuation[k].rtDown = dist;
            if (!isEffectiveSplit) {
              d.actuation[k].rtUp = dist;
            } else if (d.actuation[k].rtUp === 0) {
              d.actuation[k].rtUp = dist;
            }
          }
        }
      },
      `Set RT press ${clamped.toFixed(2)} mm`,
      { mergeIntoLast: merge },
    );
  };

  const setRtUpForTargets = (nextMm: number, merge = false) => {
    if (!hasSelection || !Number.isFinite(nextMm)) return;
    const clamped = snapStep(clamp(nextMm, minRtMm, 2.0));
    mutateDraft(
      (d) => {
        for (const k of targets) {
          const t = getTravelMm(k);
          if (d.actuationHd) {
            const u5 = Math.max(1, mmToFiveUm(clamped, t));
            if (d.actuationHd[k].rtDown5um === 0) {
              d.actuationHd[k].rtDown5um = u5;
            }
            d.actuationHd[k].rtUp5um = u5;
            d.actuation[k] = actuationHdToLegacy(d.actuationHd[k], t);
          } else {
            const dist = Math.max(1, mmToDistFor(clamped, t));
            if (d.actuation[k].rtDown === 0) {
              d.actuation[k].rtDown = dist;
            }
            d.actuation[k].rtUp = dist;
          }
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
          const t = getTravelMm(k);
          if (d.actuationHd) {
            if (d.actuationHd[k].rtDown5um > 0) {
              d.actuationHd[k].rtUp5um = d.actuationHd[k].rtDown5um;
              d.actuation[k] = actuationHdToLegacy(d.actuationHd[k], t);
            }
          } else if (d.actuation[k].rtDown > 0) {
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
          if (d.actuationHd) {
            if (enable && d.actuationHd[k].rtDown5um === 0) {
              const def5 = Math.max(1, mmToFiveUm(0.1, t));
              d.actuationHd[k].rtDown5um = def5;
              d.actuationHd[k].rtUp5um = def5;
            }
            d.actuationHd[k].continuous = enable;
            d.actuation[k] = actuationHdToLegacy(d.actuationHd[k], t);
          } else {
            if (enable && d.actuation[k].rtDown === 0) {
              const def = mmToDistFor(0.15, t);
              d.actuation[k].rtDown = def;
              d.actuation[k].rtUp = def;
            }
            d.actuation[k].continuous = enable;
          }
        }
      },
      enable ? 'Enable Continuous Rapid Trigger' : 'Disable Continuous Rapid Trigger',
    );
  };

  const meterKey = activeDepthKeyIdx !== null ? KEYS_61[activeDepthKeyIdx] ?? null : null;
  const meterTravel = meterKey ? getTravelMm(meterKey.index) : 3.5;
  const meterDepth = meterKey ? (depthsMm[meterKey.index] ?? 0) : 0;
  const meterAct = meterKey
    ? getKeyActuationMm(draft, meterKey.index, meterTravel)
    : null;
  const meterActuated = meterAct !== null && meterDepth >= meterAct && meterDepth > 0.04;

  const tachyonOn = Boolean(draft.rgb?.tachyonMode);
  const antiTouchOn = Boolean(perfConfig?.antiTouch);
  const tournamentSafeAvail = supportsTournamentSafe(draft);
  const tournamentSafeOn = Boolean(perfConfig?.tournamentSafe);
  const hyperTachyonOn = Boolean(perfConfig?.hyperTachyon);
  const priorityKeys = perfConfig?.priorityKeys ?? [];
  const muxCount = countPriorityMuxes(priorityKeys);
  const overMuxCap = muxCount > PERF_MAX_PRIORITY_MUXES;
  const hyperRates = estimateHyperTachyonRates(priorityKeys);

  const toggleAntiTouch = () => {
    if (!perfConfig) return;
    const next = !perfConfig.antiTouch;
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.antiTouch = next;
    }, `False-touch prevention ${next ? 'ON' : 'OFF'}`);
  };

  const toggleTournamentSafe = () => {
    if (!perfConfig || !tournamentSafeAvail) return;
    const next = !perfConfig.tournamentSafe;
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.tournamentSafe = next;
    }, `Tournament Safe Mode ${next ? 'ON' : 'OFF'}`);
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
    const sanitized = sanitizePriorityKeys(nextKeys, true);
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.priorityKeys = sanitized;
    }, label);
  };

  const togglePriorityKey = (keyIdx: number) => {
    if (!perfConfig) return;
    const cur = sanitizePriorityKeys(perfConfig.priorityKeys, false);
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
        'Remove a key first to add another to Tachyon 2.0.',
      );
      return;
    }
    if (!canAddPriorityKey(cur, keyIdx)) {
      addToast(
        'warn',
        `Maximum ${PERF_MAX_PRIORITY_MUXES} distinct hardware muxes`,
        'Tachyon 2.0 caps priority keys at 4 mux channels to keep scan rates ultra-fast.',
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

  const selInT2Count = targets.filter((k) => priorityKeySet.has(k)).length;
  const selAllInT2 = hasSelection && selInT2Count === targets.length;

  const togglePriorityForSelected = () => {
    if (!perfConfig || !hasSelection) return;
    const cur = sanitizePriorityKeys(perfConfig.priorityKeys, false);
    if (selAllInT2) {
      const next = cur.filter((k) => !selectedKeys.has(k));
      setPriorityKeys(next, `Remove ${targets.length} key${targets.length === 1 ? '' : 's'} from Tachyon 2.0`);
      return;
    }
    const merged = [...cur];
    let blockedKeys = false;
    let blockedMuxes = false;
    for (const k of targets) {
      if (!merged.includes(k)) {
        if (merged.length >= PERF_MAX_PRIORITY_KEYS) {
          blockedKeys = true;
        } else if (!canAddPriorityKey(merged, k)) {
          blockedMuxes = true;
        } else {
          merged.push(k);
        }
      }
    }
    const sanitized = sanitizePriorityKeys(merged, true);
    mutateDraft((d) => {
      if (!d.perfConfig) return;
      d.perfConfig.priorityKeys = sanitized;
      if (sanitized.length > 0 && !d.perfConfig.hyperTachyon) {
        d.perfConfig.hyperTachyon = true;
      }
    }, `Add ${targets.length} key${targets.length === 1 ? '' : 's'} to Tachyon 2.0`);
    if (blockedMuxes) {
      addToast(
        'warn',
        `Maximum ${PERF_MAX_PRIORITY_MUXES} distinct hardware muxes`,
        'Some selected keys were skipped — Tachyon 2.0 allows up to 4 mux channels.',
      );
    } else if (blockedKeys) {
      addToast(
        'warn',
        `Maximum ${PERF_MAX_PRIORITY_KEYS} Tachyon 2.0 keys`,
        'Some selected keys were not added — remove keys first.',
      );
    }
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
          selectedKeys={selectedKeys}
          dirtyKeys={dirtyKeys}
          onKeyClick={handleKeyClick}
          onKeyDragSelect={setKeySelected}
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
            Click or drag keys above to toggle. Shift+Click selects a range.
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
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
        </div>
      </div>

      {/* 3. Clean 3-Column Card Grid: Set Actuation Point | Rapid Trigger | Visual Feedback */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        {/* Set Actuation Point */}
        <Card className="flex flex-col gap-4">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <h2 className="font-display text-[14.5px] font-semibold text-ink">
                Actuation point
              </h2>
              {isHd && (
                <StatusPill tone="accent" dot={false} className="font-mono">
                  0.01 mm HD
                </StatusPill>
              )}
            </div>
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
                aria-label={`Decrease actuation point by ${stepMm.toFixed(2)} mm`}
                disabled={!hasSelection || actMm <= 0.1}
                onClick={() => setActuationForTargets(actMm - stepMm)}
              >
                −{stepMm.toFixed(2)}
              </Button>
              <input
                type="range"
                min={0.1}
                max={minTravel}
                step={stepMm}
                value={clamp(actMm, 0.1, minTravel)}
                disabled={!hasSelection}
                onChange={(e) => setActuationForTargets(Number(e.target.value), true)}
                aria-label="Actuation point in millimeters"
                className="flex-1 cursor-pointer"
              />
              <Button
                size="sm"
                variant="secondary"
                aria-label={`Increase actuation point by ${stepMm.toFixed(2)} mm`}
                disabled={!hasSelection || actMm >= minTravel}
                onClick={() => setActuationForTargets(actMm + stepMm)}
              >
                +{stepMm.toFixed(2)}
              </Button>
            </div>
            <div className="flex items-center justify-between gap-2 font-mono text-[11px] text-muted">
              <span>0.10 mm</span>
              <div className="flex items-center gap-1.5">
                {hasSelection && !actMixed ? (
                  <input
                    type="number"
                    min={0.1}
                    max={minTravel}
                    step={stepMm}
                    value={Number(actMm.toFixed(2))}
                    onChange={(e) => {
                      const v = parseFloat(e.target.value);
                      if (Number.isFinite(v)) setActuationForTargets(v, true);
                    }}
                    aria-label="Exact actuation point in millimeters"
                    className="w-[68px] rounded-md border border-line bg-field px-1.5 py-0.5 text-center font-mono text-[13px] font-bold text-accent tabular-nums focus:border-accent focus:outline-none"
                  />
                ) : (
                  <span className="text-[14px] font-bold text-accent tabular-nums">
                    {!hasSelection ? '-' : 'Mixed'}
                  </span>
                )}
                <span className="text-[11px] text-muted">mm</span>
              </div>
              <span>{minTravel.toFixed(2)} mm</span>
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <CapsLabel>Quick stops</CapsLabel>
            <div className="flex flex-wrap gap-1.5">
              {[0.1, 0.3, 0.4, 0.8, 1.2, 1.6, 2.2].map((v) => {
                if (v > minTravel) return null;
                const active = hasSelection && !actMixed && Math.abs(actMm - v) < 0.008;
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
            ~5.25 kHz full-board scan · 8,000 Hz USB polling.
          </p>
        </Card>

        {/* Rapid Trigger + Continuous RT */}
        <Card className="flex flex-col gap-4">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <h2 className="font-display text-[14.5px] font-semibold text-ink">
                Rapid Trigger
              </h2>
              <HelpDot title={HELP_POPOVERS.rtSensitivity.paragraphs.join(' ')} />
            </div>
            <Switch
              label="Enable Rapid Trigger for selected keys"
              checked={rtAllOn}
              disabled={!hasSelection}
              onChange={() => toggleRtForTargets()}
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-[12.5px] font-medium text-body">
              Split press / release
            </span>
            <div className="flex items-center gap-2">
              <span
                title="0.05–0.10 mm is the esports sweet spot: instant counter-strafe & osu! resets well above Hall sensor noise."
                className="rounded-full border border-[#1E3A2F] bg-[#0F241C] px-2 py-0.5 font-mono text-[10px] font-semibold text-[#4ADE80]"
              >
                0.05–0.10 mm esports
              </span>
              <Switch
                label="Split Rapid Trigger press and release sensitivity"
                checked={isEffectiveSplit && rtAnyOn}
                disabled={!rtAnyOn}
                onChange={() => toggleSplitRt()}
              />
            </div>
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
                disabled={!rtAnyOn || rtDownMm <= minRtMm}
                onClick={() => setRtDownForTargets(rtDownMm - stepMm)}
              >
                −
              </Button>
              <input
                type="range"
                min={minRtMm}
                max={2.0}
                step={stepMm}
                value={clamp(rtDownMm, minRtMm, 2.0)}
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
                onClick={() => setRtDownForTargets(rtDownMm + stepMm)}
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
                  disabled={!rtAnyOn || rtUpMm <= minRtMm}
                  onClick={() => setRtUpForTargets(rtUpMm - stepMm)}
                >
                  −
                </Button>
                <input
                  type="range"
                  min={minRtMm}
                  max={2.0}
                  step={stepMm}
                  value={clamp(rtUpMm, minRtMm, 2.0)}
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
                  onClick={() => setRtUpForTargets(rtUpMm + stepMm)}
                >
                  +
                </Button>
              </div>
            </div>
          )}

          {isUltraFineRt && (
            <div className="rounded-lg border border-line-subtle bg-field px-2.5 py-1.5 text-[11px] leading-snug text-muted">
              Ultra-fine &lt;0.05 mm RT enabled — works best mid-stroke; 0.05–0.10 mm is recommended for zero-chatter esports consistency.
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

      {/* 4. LeiifaMLv2 v2.14 Performance Tuning: False-Touch Prevention & Tachyon 2.0 */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* Anti-Accidental-Touch (False-Touch Prevention) */}
        <Card className="flex flex-col gap-3">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <h2 className="font-display text-[14.5px] font-semibold text-ink truncate">
                Anti-accidental touch
              </h2>
              <HelpDot title={HELP_POPOVERS.antiTouch.paragraphs.join(' ')} />
            </div>
            <div className="flex items-center gap-2.5 shrink-0">
              {perfConfig ? (
                <StatusPill tone={antiTouchOn ? 'warn' : 'ok'} dot={false}>
                  {antiTouchOn ? 'Rest shield' : '0.10 mm'}
                </StatusPill>
              ) : (
                <StatusPill tone="warn" dot={false}>
                  v2.14+
                </StatusPill>
              )}
              <Switch
                label="Enable anti-accidental touch rest shield"
                checked={antiTouchOn}
                disabled={!perfConfig}
                onChange={() => toggleAntiTouch()}
              />
            </div>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Prevents accidental presses while resting fingers.
          </p>

          {perfConfig && (
            <div className="mt-auto flex items-center justify-between gap-3 border-t border-line-subtle pt-3">
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="text-[13px] font-semibold text-ink">
                    Tournament Safe Mode
                  </span>
                  <HelpDot title={HELP_POPOVERS.tournamentSafe.paragraphs.join(' ')} />
                  {tournamentSafeAvail ? (
                    <StatusPill tone={tournamentSafeOn ? 'ok' : 'neutral'} dot={tournamentSafeOn}>
                      {tournamentSafeOn ? '1:1 Safe' : 'Off'}
                    </StatusPill>
                  ) : (
                    <StatusPill tone="warn" dot={false}>
                      v2.15+
                    </StatusPill>
                  )}
                </div>
                <p className="mt-0.5 text-[11.5px] leading-snug text-muted">
                  CS2 / Vanguard / FACEIT 1:1 — disables SOCD Null-Bind, Macros &amp; multi-action DKS while keeping RT, 8K &amp; Tachyon 2.0 active.
                </p>
              </div>
              <Switch
                label="Enable Tournament Safe Mode"
                checked={tournamentSafeOn}
                disabled={!tournamentSafeAvail}
                onChange={() => toggleTournamentSafe()}
              />
            </div>
          )}

          {!perfConfig && (
            <InfoBox tone="warn" icon="warning" title="Requires LeiifaMLv2 v2.14+">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span>Update in Firmware Hub to unlock Anti-accidental touch and Tachyon 2.0.</span>
                <Button
                  size="sm"
                  variant="primary"
                  onClick={() => setActiveTab('firmware')}
                >
                  Open Firmware Hub
                </Button>
              </div>
            </InfoBox>
          )}
        </Card>

        {/* Tachyon 2.0 (Priority Keys) */}
        <Card className="flex flex-col gap-3" highlight={Boolean(perfConfig && hyperTachyonOn && tachyonOn)}>
          <div className="flex items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2 min-w-0">
              <h2 className="font-display text-[14.5px] font-semibold text-ink truncate">
                Tachyon 2.0
              </h2>
              <HelpDot title={HELP_POPOVERS.hyperTachyon.paragraphs.join(' ')} />
              {perfConfig && (
                <>
                  <span className="rounded-full border border-line bg-field px-2 py-0.5 font-mono text-[11px] text-muted tabular-nums">
                    {priorityKeys.length} / {PERF_MAX_PRIORITY_KEYS} keys
                  </span>
                  <span
                    className={`rounded-full border px-2 py-0.5 font-mono text-[11px] tabular-nums ${
                      overMuxCap
                        ? 'border-warn-border bg-warn-bg text-warn font-semibold'
                        : 'border-line bg-field text-muted'
                    }`}
                  >
                    {muxCount} / {PERF_MAX_PRIORITY_MUXES} muxes
                  </span>
                </>
              )}
              {perfConfig && hyperTachyonOn && priorityKeys.length > 0 && (
                <StatusPill
                  tone={tachyonOn ? 'ok' : 'warn'}
                  dot={tachyonOn}
                  className="font-mono"
                >
                  {tachyonOn ? 'Active' : 'Standby'}
                </StatusPill>
              )}
            </div>
            <div className="flex items-center gap-2.5 shrink-0">
              {!perfConfig && (
                <StatusPill tone="warn" dot={false}>
                  v2.14+
                </StatusPill>
              )}
              <Switch
                label="Enable Tachyon 2.0 priority key scanning"
                checked={hyperTachyonOn}
                disabled={!perfConfig}
                onChange={() => toggleHyperTachyon()}
              />
            </div>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Max scan rate on your main keys. Fewer keys = faster scan.
          </p>

          {!perfConfig ? (
            <InfoBox tone="warn" icon="warning" title="Requires LeiifaMLv2 v2.14+">
              Update in Firmware Hub to unlock Tachyon 2.0 priority scanning.
            </InfoBox>
          ) : (
            <>
              {overMuxCap && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-warn-border bg-warn-bg px-3 py-2 text-[12px]">
                  <span className="text-ink">
                    Priority keys span <strong>{muxCount}</strong> muxes (v2.15 limit is{' '}
                    <strong>{PERF_MAX_PRIORITY_MUXES}</strong>).
                  </span>
                  <Button
                    size="sm"
                    variant="primary"
                    onClick={() =>
                      setPriorityKeys(
                        trimPriorityKeysToMaxMuxes(priorityKeys),
                        'Trim Tachyon 2.0 keys to 4 muxes',
                      )
                    }
                  >
                    Trim to 4 muxes
                  </Button>
                </div>
              )}

              {hyperTachyonOn && !tachyonOn && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-warn-border bg-warn-bg px-3 py-2 text-[12px]">
                  <span className="text-ink">
                    Tachyon Mode is <strong className="font-semibold">OFF</strong> — turn it on to activate.
                  </span>
                  <Button size="sm" variant="primary" onClick={enableTachyonMode}>
                    Turn on Tachyon
                  </Button>
                </div>
              )}

              {/* 1-Click Presets */}
              <div className="flex flex-wrap items-center gap-1.5">
                {HYPER_TACHYON_PRESETS.map((preset) => {
                  const active = presetMatches(preset.keys);
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() =>
                        setPriorityKeys(
                          preset.keys,
                          `Set Tachyon 2.0 preset: ${preset.label}`,
                        )
                      }
                      className={`rounded-md border px-2.5 py-1 font-mono text-[11.5px] cursor-pointer transition-colors ${
                        active
                          ? 'border-accent bg-accent text-on-accent font-semibold'
                          : 'border-line bg-field text-body hover:border-[#343E52] hover:text-ink'
                      }`}
                    >
                      {preset.label}
                    </button>
                  );
                })}
                <span className="mx-1 h-3.5 w-px bg-[#232938]" aria-hidden="true" />
                <button
                  type="button"
                  disabled={priorityKeys.length === 0}
                  onClick={() =>
                    setPriorityKeys([], 'Clear Tachyon 2.0 priority keys')
                  }
                  className="rounded-md px-2 py-1 text-[11.5px] font-medium text-muted hover:bg-field hover:text-[#F87171] cursor-pointer disabled:opacity-40 disabled:cursor-default"
                >
                  Clear
                </button>
              </div>

              {/* Selected Key Badges + RT-Style Selected Toggle */}
              <div className="flex flex-col gap-2 border-t border-line-subtle pt-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2 min-h-[26px]">
                  <div className="flex flex-wrap items-center gap-1.5 min-w-0 flex-1">
                    {priorityKeys.length === 0 ? (
                      <span className="text-[12px] text-muted">
                        No keys assigned — select keys above or pick a preset.
                      </span>
                    ) : (
                      priorityKeys.map((kIdx) => (
                        <button
                          key={kIdx}
                          type="button"
                          onClick={() => togglePriorityKey(kIdx)}
                          title={`Remove ${KEYS_61[kIdx]?.label ?? kIdx}`}
                          className="inline-flex items-center gap-1 rounded-md border border-line bg-field px-2 py-0.5 font-mono text-[11.5px] font-semibold text-ink hover:border-[#F87171] hover:text-[#F87171] cursor-pointer"
                        >
                          <span>{KEYS_61[kIdx]?.shortLabel ?? kIdx}</span>
                          <span className="text-muted">×</span>
                        </button>
                      ))
                    )}
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    <span className="text-[11.5px] font-medium text-muted">
                      {!hasSelection
                        ? 'Select keys above'
                        : targets.length === 1
                          ? `Selected: ${KEYS_61[targets[0]]?.shortLabel ?? targets[0]}`
                          : `Selected (${targets.length})`}
                    </span>
                    <Switch
                      label="Enable Tachyon 2.0 for selected keys"
                      checked={selAllInT2}
                      disabled={!hasSelection}
                      onChange={() => togglePriorityForSelected()}
                    />
                  </div>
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
                      {priorityKeys.length > 0
                        ? `~${hyperRates.otherKhz.toFixed(2)} kHz (normal 5.25 kHz)`
                        : '5.25 kHz'}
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
