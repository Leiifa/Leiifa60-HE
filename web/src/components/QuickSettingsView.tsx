import { useMemo } from 'react';
import { KEYS_61, KEY_COUNT } from '@/layout/keys61';
import {
  PERF_MAX_PRIORITY_MUXES,
  RGB_BASE_MODES,
  RGB_PRESET_NAMES,
  actuationHdToLegacy,
  canAddPriorityKey,
  estimateHyperTachyonRates,
  getKeyActuationMm,
  getKeyRtDownMm,
  getKeyRtUpMm,
  isKeyRtContinuous,
  isKeyRtEnabled,
  mmToDistFor,
  mmToFiveUm,
  supportsTournamentSafe,
  type LibhmkStatus,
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

const WASD_SET = new Set([16, 29, 30, 31]);

interface QuickPreset {
  id: string;
  name: string;
  spec: string;
  apply: (draft: LibhmkStatus, travelByKey: readonly number[]) => void;
  matches: (draft: LibhmkStatus, travelByKey: readonly number[]) => boolean;
}

function setKeyActSpec(
  d: LibhmkStatus,
  index: number,
  travel: number,
  actMm: number,
  rtMm: number,
  continuous: boolean,
): void {
  if (d.actuationHd) {
    const rt5 = rtMm > 0 ? Math.max(1, mmToFiveUm(rtMm, travel)) : 0;
    d.actuationHd[index] = {
      act5um: Math.max(2, mmToFiveUm(actMm, travel)),
      rtDown5um: rt5,
      rtUp5um: rt5,
      continuous: rt5 > 0 && continuous,
    };
    d.actuation[index] = actuationHdToLegacy(d.actuationHd[index], travel);
  } else {
    const rt = rtMm > 0 ? mmToDistFor(rtMm, travel) : 0;
    d.actuation[index] = {
      actuationPoint: mmToDistFor(actMm, travel),
      rtDown: rt,
      rtUp: rt,
      continuous: rt > 0 && continuous,
    };
  }
}

function keyMatchesSpec(
  draft: LibhmkStatus,
  index: number,
  travel: number,
  actMm: number,
  rtMm: number,
  continuous: boolean,
): boolean {
  if (draft.actuationHd?.[index]) {
    const hd = draft.actuationHd[index];
    const expectedAct = Math.max(2, mmToFiveUm(actMm, travel));
    const expectedRt = rtMm > 0 ? Math.max(1, mmToFiveUm(rtMm, travel)) : 0;
    return (
      Math.abs(hd.act5um - expectedAct) <= 1 &&
      Math.abs(hd.rtDown5um - expectedRt) <= 1 &&
      Math.abs(hd.rtUp5um - expectedRt) <= 1 &&
      hd.continuous === continuous
    );
  }
  const a = draft.actuation[index];
  if (!a) return false;
  const expectedAct = mmToDistFor(actMm, travel);
  const expectedRt = rtMm > 0 ? mmToDistFor(rtMm, travel) : 0;
  return (
    Math.abs(a.actuationPoint - expectedAct) <= 1 &&
    Math.abs(a.rtDown - expectedRt) <= 1 &&
    Math.abs(a.rtUp - expectedRt) <= 1 &&
    a.continuous === continuous
  );
}

const QUICK_PRESETS: readonly QuickPreset[] = [
  {
    id: 'fps-comp',
    name: 'FPS Competitive',
    spec: 'WASD 0.40 mm · CRT 0.15 mm',
    apply: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        const t = travel[i] ?? 3.5;
        if (WASD_SET.has(i)) {
          setKeyActSpec(d, i, t, 0.4, 0.15, true);
        } else {
          setKeyActSpec(d, i, t, 1.2, 0, false);
        }
      }
    },
    matches: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        const t = travel[i] ?? 3.5;
        const ok = WASD_SET.has(i)
          ? keyMatchesSpec(d, i, t, 0.4, 0.15, true)
          : keyMatchesSpec(d, i, t, 1.2, 0, false);
        if (!ok) return false;
      }
      return true;
    },
  },
  {
    id: 'rt-pro',
    name: 'Rapid Trigger Pro',
    spec: 'All 61 · 0.50 mm · CRT 0.20 mm',
    apply: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        setKeyActSpec(d, i, travel[i] ?? 3.5, 0.5, 0.2, true);
      }
    },
    matches: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        if (!keyMatchesSpec(d, i, travel[i] ?? 3.5, 0.5, 0.2, true)) return false;
      }
      return true;
    },
  },
  {
    id: 'balanced-typing',
    name: 'Balanced Typing',
    spec: 'All 61 · 1.60 mm · RT Off',
    apply: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        setKeyActSpec(d, i, travel[i] ?? 3.5, 1.6, 0, false);
      }
    },
    matches: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        if (!keyMatchesSpec(d, i, travel[i] ?? 3.5, 1.6, 0, false)) return false;
      }
      return true;
    },
  },
  {
    id: 'tactile-safe',
    name: 'Tactile Safe',
    spec: 'All 61 · 2.20 mm · RT Off',
    apply: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        setKeyActSpec(d, i, travel[i] ?? 3.5, 2.2, 0, false);
      }
    },
    matches: (d, travel) => {
      for (let i = 0; i < KEY_COUNT; i++) {
        if (!keyMatchesSpec(d, i, travel[i] ?? 3.5, 2.2, 0, false)) return false;
      }
      return true;
    },
  },
];

function advBadgeForKey(status: LibhmkStatus, keyIdx: number): string | undefined {
  for (const ak of status.advancedKeys) {
    if (ak.data.kind === 'none' || ak.layer !== 0) continue;
    const hit =
      ak.key === keyIdx ||
      (ak.data.kind === 'null_bind' && ak.data.secondaryKey === keyIdx);
    if (!hit) continue;
    switch (ak.data.kind) {
      case 'null_bind':
        return ak.data.behavior === 4 ? 'RS' : 'SOCD';
      case 'dks':
        return 'DKS';
      case 'tap_hold':
        return 'MT';
      case 'toggle':
        return 'TGL';
      case 'macro':
        return 'MAC';
    }
  }
  return undefined;
}

export function QuickSettingsView() {
  const {
    source,
    draft,
    dirtyKeys,
    mutateDraft,
    selectedKeys,
    handleKeyClick,
    setKeySelected,
    localPrefs,
    getTravelMm,
    boardFinish,
    setBoardFinish,
    accentHex,
    demoKeyPressStart,
    demoKeyPressEnd,
    setActiveTab,
    addToast,
  } = useStudio();
  const { depthsMm } = useTelemetry();

  const isDemo = source === 'demo';

  const keyMeta = useMemo<readonly (KeyVisualMeta | undefined)[]>(() => {
    if (!draft) return [];
    return KEYS_61.map((k) => {
      const act = draft.actuation[k.index];
      const travel = getTravelMm(k.index);
      const perKey = draft.rgbPerKey[k.index];
      const baseColor = draft.rgb?.baseColorA;
      const rgb: readonly [number, number, number] | undefined =
        draft.rgb?.baseMode === 3 && perKey
          ? [perKey.r, perKey.g, perKey.b]
          : baseColor && draft.rgb && draft.rgb.baseMode > 0
          ? [baseColor.r, baseColor.g, baseColor.b]
          : undefined;
      const isT2 =
        Boolean(draft.perfConfig?.hyperTachyon) &&
        Boolean(draft.perfConfig?.priorityKeys.includes(k.index));
      const rtOn = isKeyRtEnabled(draft, k.index);
      return {
        actuationMm: getKeyActuationMm(draft, k.index, travel),
        rtDownMm: rtOn ? getKeyRtDownMm(draft, k.index, travel) : 0,
        rtUpMm: rtOn ? getKeyRtUpMm(draft, k.index, travel) : 0,
        continuousRt: isKeyRtContinuous(draft, k.index),
        highlighted: isT2,
        tintColor: isT2 ? '#22C55E' : undefined,
        advBadge: advBadgeForKey(draft, k.index) ?? (isT2 ? 'T2' : undefined),
        rgb,
      };
    });
  }, [draft, getTravelMm]);

  const boardStats = useMemo(() => {
    if (!draft) {
      return { minAct: 0.4, maxAct: 1.6, rtCount: 0, crtCount: 0, advCount: 0 };
    }
    let minAct = Infinity;
    let maxAct = 0;
    let rtCount = 0;
    let crtCount = 0;
    for (let i = 0; i < KEY_COUNT; i++) {
      const mm = getKeyActuationMm(draft, i, getTravelMm(i));
      if (mm < minAct) minAct = mm;
      if (mm > maxAct) maxAct = mm;
      if (isKeyRtEnabled(draft, i)) {
        rtCount++;
        if (isKeyRtContinuous(draft, i)) crtCount++;
      }
    }
    const advCount = draft.advancedKeys.filter((k) => k.data.kind !== 'none').length;
    return {
      minAct: Number.isFinite(minAct) ? minAct : 1.5,
      maxAct: maxAct > 0 ? maxAct : 1.5,
      rtCount,
      crtCount,
      advCount,
    };
  }, [draft, getTravelMm]);

  const activePresetId = useMemo(() => {
    if (!draft) return null;
    const found = QUICK_PRESETS.find((p) =>
      p.matches(draft, localPrefs.switchTravelMm),
    );
    return found?.id ?? null;
  }, [draft, localPrefs.switchTravelMm]);

  if (!draft) {
    return (
      <InfoBox tone="neutral" icon="info" title="LeiifaMLv2 mode required">
        Connect MAD60 HE V2 running LeiifaMLv2 or switch demo mode to LeiifaMLv2.
      </InfoBox>
    );
  }

  const tachyonOn = Boolean(draft.rgb?.tachyonMode);
  const rgbBrightnessPct = draft.rgb
    ? Math.round((draft.rgb.brightness / 255) * 100)
    : 0;
  const rgbModeLabel = draft.rgb
    ? draft.rgb.presetId < RGB_PRESET_NAMES.length
      ? RGB_PRESET_NAMES[draft.rgb.presetId]
      : RGB_BASE_MODES.find((m) => m.id === draft.rgb?.baseMode)?.name ?? 'Custom'
    : 'Unavailable';

  const handleToggleTachyon = () => {
    mutateDraft((d) => {
      if (!d.rgb) return;
      d.rgb.tachyonMode = !d.rgb.tachyonMode;
      d.rgb.presetId = 0xff;
    }, tachyonOn ? 'Disable Tachyon Mode' : 'Enable Tachyon Mode');
  };

  const handleApplyPreset = (preset: QuickPreset) => {
    mutateDraft((d) => {
      preset.apply(d, localPrefs.switchTravelMm);
    }, `Apply Performance Preset: ${preset.name}`);
    addToast('ok', `Applied "${preset.name}"`, 'Review and save in the bottom draft bar.');
  };

  const actRangeText =
    Math.abs(boardStats.minAct - boardStats.maxAct) < 0.02
      ? `${boardStats.minAct.toFixed(2)} mm`
      : `${boardStats.minAct.toFixed(2)}-${boardStats.maxAct.toFixed(2)} mm`;

  return (
    <div className="flex flex-col gap-4 w-full">
      {/* 1. Floating Keyboard61 directly on #0D0F13 canvas (ZERO outer card box!) */}
      <div className="mx-auto w-full max-w-[880px] flex flex-col gap-2.5">
        <Keyboard61
          mode="telemetry"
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
          rgbBrightness={
            draft.rgb ? Math.min(1, draft.rgb.brightness / 255) : 0.35
          }
        />

        {/* Compact Board Summary Strip + Finish Switcher */}
        <div className="flex flex-wrap items-center justify-between gap-2 px-1">
          <div className="flex flex-wrap items-center gap-2 font-mono text-[11.5px]">
            <span className="inline-flex items-center rounded-full border border-line-subtle bg-[#12161E] px-3 py-0.5 text-body tabular-nums">
              Act {actRangeText}
            </span>
            <span className="inline-flex items-center gap-1.5 rounded-full border border-line-subtle bg-[#12161E] px-3 py-0.5 text-ink tabular-nums">
              <span
                className="h-1.5 w-1.5 rounded-full"
                style={{
                  backgroundColor: boardStats.rtCount > 0 ? accentHex : '#555D6D',
                }}
              />
              RT · {boardStats.rtCount} keys
            </span>
            <span className="inline-flex items-center rounded-full border border-line-subtle bg-[#12161E] px-3 py-0.5 text-muted tabular-nums">
              Adv · {boardStats.advCount}/32
            </span>
            {draft.perfConfig?.tournamentSafe && (
              <span className="inline-flex items-center gap-1.5 rounded-full border border-[#1E3A2F] bg-[#0F241C] px-3 py-0.5 font-semibold text-[#4ADE80]">
                <span className="h-1.5 w-1.5 rounded-full bg-[#4ADE80]" />
                Tournament Safe
              </span>
            )}
          </div>

          <div className="flex items-center gap-3">
            <div className="inline-flex items-center gap-1.5 text-[11.5px] font-medium">
              <button
                type="button"
                onClick={() => setBoardFinish('black')}
                aria-pressed={boardFinish === 'black'}
                className={`cursor-pointer transition-colors ${
                  boardFinish === 'black'
                    ? 'text-ink underline decoration-accent decoration-2'
                    : 'text-muted hover:text-ink'
                }`}
              >
                Black
              </button>
              <span className="text-line" aria-hidden="true">/</span>
              <button
                type="button"
                onClick={() => setBoardFinish('white')}
                aria-pressed={boardFinish === 'white'}
                className={`cursor-pointer transition-colors ${
                  boardFinish === 'white'
                    ? 'text-ink underline decoration-accent decoration-2'
                    : 'text-muted hover:text-ink'
                }`}
              >
                White
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* 2. One-Click Performance Presets */}
      <div>
        <div className="mb-2.5 flex items-baseline justify-between">
          <CapsLabel>Performance presets</CapsLabel>
          <span className="text-[11.5px] text-muted">
            Stage board-wide actuation and Rapid Trigger settings into your draft.
          </span>
        </div>
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
          {QUICK_PRESETS.map((preset) => {
            const isActive = activePresetId === preset.id;
            return (
              <button
                key={preset.id}
                type="button"
                aria-pressed={isActive}
                onClick={() => handleApplyPreset(preset)}
                className={`flex flex-col gap-1.5 rounded-xl border px-3.5 py-2.5 text-left transition-colors cursor-pointer ${
                  isActive
                    ? 'border-accent bg-panel-hi'
                    : 'border-line-subtle bg-[#12161E] hover:border-[#343E52] hover:bg-[#171C26]'
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[13px] font-semibold text-ink">
                    {preset.name}
                  </span>
                  {isActive && (
                    <StatusPill tone="accent" dot={false}>
                      Active
                    </StatusPill>
                  )}
                </div>
                <span className="font-mono text-[11px] text-muted">
                  {preset.spec}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      {/* 3. Profile Overview & Quick Actions 3-Column Card Grid */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        {/* Card 1: Active Actuation & RT Summary */}
        <Card className="flex flex-col gap-3.5">
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-display text-[14.5px] font-semibold text-ink">
              Active actuation &amp; RT
            </h2>
            <StatusPill tone={boardStats.rtCount > 0 ? 'accent' : 'neutral'} dot={false}>
              {boardStats.rtCount > 0 ? `${boardStats.rtCount} RT` : 'RT Off'}
            </StatusPill>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Current actuation range and Rapid Trigger key counts for this profile.
          </p>

          <div className="pt-1 border-t border-line-subtle">
            <SpecRow label="Actuation range" value={actRangeText} mono />
            <SpecRow
              label="Rapid Trigger keys"
              value={`${boardStats.rtCount} / ${KEY_COUNT}`}
              mono
            />
            <SpecRow
              label="Continuous RT"
              value={`${boardStats.crtCount} / ${KEY_COUNT}`}
              mono
              last
            />
          </div>

          <div className="mt-auto pt-1">
            <Button
              variant="primary"
              size="sm"
              className="w-full"
              onClick={() => setActiveTab('actuation')}
            >
              Tune per-key actuation &amp; RT
            </Button>
          </div>
        </Card>

        {/* Card 2: Tachyon Mode & USB Polling */}
        <Card className="flex flex-col gap-3.5">
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-display text-[14.5px] font-semibold text-ink">
              Tachyon Mode &amp; USB polling
            </h2>
            <Switch
              label="Enable Tachyon Mode"
              checked={tachyonOn}
              onChange={() => handleToggleTachyon()}
            />
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Pauses RGB animations for minimum jitter while keeping static RGB lit.
          </p>

          {draft.perfConfig && (() => {
            const pc = draft.perfConfig;
            const selTargets = Array.from(selectedKeys).sort((a, b) => a - b);
            const hasSel = selTargets.length > 0;
            const selInT2 = selTargets.filter(
              (k) => pc.hyperTachyon && pc.priorityKeys.includes(k),
            ).length;
            const t2AllOn = hasSel && selInT2 === selTargets.length;
            const summary = (() => {
              if (!pc.hyperTachyon || pc.priorityKeys.length === 0) return 'Off';
              const r = estimateHyperTachyonRates(pc.priorityKeys);
              return tachyonOn
                ? `${pc.priorityKeys.length} keys · ~${r.priorityKhz} kHz`
                : `Standby (${pc.priorityKeys.length} keys)`;
            })();
            return (
              <div
                className={`flex items-center justify-between gap-2 rounded-lg border border-line-subtle bg-field px-3 py-2 ${!hasSel ? 'opacity-60' : ''}`}
              >
                <div className="min-w-0">
                  <div className="text-[12.5px] font-semibold text-ink">Tachyon 2.0</div>
                  <div className="font-mono text-[11px] text-muted truncate">{summary}</div>
                </div>
                <Switch
                  label="Enable Tachyon 2.0 for selected keys"
                  checked={t2AllOn}
                  disabled={!hasSel}
                  onChange={() => {
                    if (!hasSel) return;
                    let blockedKeys = false;
                    let blockedMuxes = false;
                    mutateDraft((d) => {
                      if (!d.perfConfig) return;
                      if (t2AllOn) {
                        d.perfConfig.priorityKeys = d.perfConfig.priorityKeys.filter(
                          (k) => !selectedKeys.has(k),
                        );
                        if (d.perfConfig.priorityKeys.length === 0) {
                          d.perfConfig.hyperTachyon = false;
                        }
                      } else {
                        const merged = [...d.perfConfig.priorityKeys];
                        for (const k of selTargets) {
                          if (!merged.includes(k)) {
                            if (merged.length >= 8) {
                              blockedKeys = true;
                            } else if (!canAddPriorityKey(merged, k)) {
                              blockedMuxes = true;
                            } else {
                              merged.push(k);
                            }
                          }
                        }
                        d.perfConfig.priorityKeys = merged.sort((a, b) => a - b);
                        if (d.perfConfig.priorityKeys.length > 0) {
                          d.perfConfig.hyperTachyon = true;
                        }
                      }
                    }, t2AllOn ? 'Remove selected from Tachyon 2.0' : 'Add selected to Tachyon 2.0');
                    if (blockedMuxes) {
                      addToast(
                        'warn',
                        `Maximum ${PERF_MAX_PRIORITY_MUXES} distinct hardware muxes`,
                        'Tachyon 2.0 caps priority keys at 4 mux channels for peak scan speed.',
                      );
                    } else if (blockedKeys) {
                      addToast(
                        'warn',
                        'Maximum 8 Tachyon 2.0 keys',
                        'Remove a key first to add another.',
                      );
                    }
                  }}
                />
              </div>
            );
          })()}

          {draft.perfConfig && (() => {
            const avail = supportsTournamentSafe(draft);
            const active = Boolean(draft.perfConfig.tournamentSafe);
            return (
              <div className="flex items-center justify-between gap-2 rounded-lg border border-line-subtle bg-field px-3 py-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span className="text-[12.5px] font-semibold text-ink">
                      Tournament Safe Mode
                    </span>
                    <HelpDot title={HELP_POPOVERS.tournamentSafe.paragraphs.join(' ')} />
                    {!avail && (
                      <StatusPill tone="warn" dot={false}>
                        v2.15+
                      </StatusPill>
                    )}
                  </div>
                  <div className="text-[11px] text-muted leading-snug">
                    CS2 / Vanguard / FACEIT 1:1 — disables SOCD, Macros &amp; DKS; keeps RT, 8K &amp; Tachyon 2.0.
                  </div>
                </div>
                <Switch
                  label="Enable Tournament Safe Mode"
                  checked={active}
                  disabled={!avail}
                  onChange={() => {
                    if (!avail) return;
                    const next = !active;
                    mutateDraft((d) => {
                      if (!d.perfConfig) return;
                      d.perfConfig.tournamentSafe = next;
                    }, `Tournament Safe Mode ${next ? 'ON' : 'OFF'}`);
                  }}
                />
              </div>
            );
          })()}

          <div className="mt-auto pt-1 border-t border-line-subtle">
            <SpecRow
              label="USB polling"
              value={draft.options.highPollingRateEnabled ? '8,000 Hz' : '1,000 Hz'}
              mono
            />
            <SpecRow
              label="Anti-accidental touch"
              value={
                draft.perfConfig
                  ? draft.perfConfig.antiTouch
                    ? 'Rest shield'
                    : '0.10 mm'
                  : 'v2.14+'
              }
              last
            />
          </div>
        </Card>

        {/* Card 3: Quick Lighting & Shortcuts */}
        <Card className="flex flex-col gap-3.5">
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-display text-[14.5px] font-semibold text-ink">
              Lighting &amp; shortcuts
            </h2>
            <StatusPill tone={rgbBrightnessPct > 0 && !tachyonOn ? 'ok' : 'neutral'} dot={false}>
              {tachyonOn ? 'Paused' : `${rgbBrightnessPct}%`}
            </StatusPill>
          </div>

          <p className="text-[12.5px] leading-relaxed text-muted">
            Open layered lighting or remap keys and Fn layers.
          </p>

          <div className="pt-1 border-t border-line-subtle">
            <SpecRow label="RGB scene" value={rgbModeLabel} />
            <SpecRow
              label="Brightness"
              value={tachyonOn ? `${rgbBrightnessPct}% (Tachyon)` : `${rgbBrightnessPct}%`}
              mono
            />
            <SpecRow
              label="Advanced keys"
              value={`${boardStats.advCount} / 32`}
              mono
              last
            />
          </div>

          <div className="mt-auto flex flex-wrap gap-2 pt-1">
            <Button
              variant="secondary"
              size="sm"
              className="flex-1"
              onClick={() => setActiveTab('lighting')}
            >
              Open lighting
            </Button>
            <Button
              variant="secondary"
              size="sm"
              className="flex-1"
              onClick={() => setActiveTab('remap')}
            >
              Open remap
            </Button>
          </div>
        </Card>
      </div>
    </div>
  );
}
export default QuickSettingsView;
