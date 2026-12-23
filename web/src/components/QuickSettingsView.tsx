import { useMemo } from 'react';
import { KEYS_61, KEY_COUNT } from '@/layout/keys61';
import {
  RGB_BASE_MODES,
  RGB_PRESET_NAMES,
  displayMmFor,
  estimateHyperTachyonRates,
  mmToDistFor,
  type LibhmkStatus,
} from '@/hid';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from './Keyboard61';
import {
  Button,
  CapsLabel,
  Card,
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

function keyMatchesSpec(
  draft: LibhmkStatus,
  index: number,
  travel: number,
  actMm: number,
  rtMm: number,
  continuous: boolean,
): boolean {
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
          const rt = mmToDistFor(0.15, t);
          d.actuation[i] = {
            actuationPoint: mmToDistFor(0.4, t),
            rtDown: rt,
            rtUp: rt,
            continuous: true,
          };
        } else {
          d.actuation[i] = {
            actuationPoint: mmToDistFor(1.2, t),
            rtDown: 0,
            rtUp: 0,
            continuous: false,
          };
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
        const t = travel[i] ?? 3.5;
        const rt = mmToDistFor(0.2, t);
        d.actuation[i] = {
          actuationPoint: mmToDistFor(0.5, t),
          rtDown: rt,
          rtUp: rt,
          continuous: true,
        };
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
        const t = travel[i] ?? 3.5;
        d.actuation[i] = {
          actuationPoint: mmToDistFor(1.6, t),
          rtDown: 0,
          rtUp: 0,
          continuous: false,
        };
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
        const t = travel[i] ?? 3.5;
        d.actuation[i] = {
          actuationPoint: mmToDistFor(2.2, t),
          rtDown: 0,
          rtUp: 0,
          continuous: false,
        };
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
      return {
        actuationMm: act ? displayMmFor(act.actuationPoint, travel) : undefined,
        rtDownMm: act && act.rtDown > 0 ? displayMmFor(act.rtDown, travel) : 0,
        rtUpMm: act && act.rtUp > 0 ? displayMmFor(act.rtUp, travel) : 0,
        continuousRt: act?.continuous ?? false,
        advBadge: advBadgeForKey(draft, k.index),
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
      const a = draft.actuation[i];
      const mm = displayMmFor(a.actuationPoint, getTravelMm(i));
      if (mm < minAct) minAct = mm;
      if (mm > maxAct) maxAct = mm;
      if (a.rtDown > 0) {
        rtCount++;
        if (a.continuous) crtCount++;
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
            Tachyon Mode pauses animated LED updates (keeping static RGB lit for dark rooms) and
            activates Hyper-Tachyon priority scanning.
          </p>

          <div className="mt-auto pt-1 border-t border-line-subtle">
            <SpecRow
              label="USB polling"
              value={draft.options.highPollingRateEnabled ? '8,000 Hz' : '1,000 Hz'}
              mono
            />
            <SpecRow
              label="False-touch shield"
              value={
                draft.perfConfig
                  ? draft.perfConfig.antiTouch
                    ? 'On (rest shield)'
                    : 'Off (0.10 mm)'
                  : 'v2.14+'
              }
            />
            <SpecRow
              label="Hyper-Tachyon"
              value={(() => {
                const pc = draft.perfConfig;
                if (!pc) return 'v2.14+';
                if (!pc.hyperTachyon || pc.priorityKeys.length === 0) return 'Off';
                const r = estimateHyperTachyonRates(pc.priorityKeys.length);
                return tachyonOn
                  ? `${pc.priorityKeys.length} keys · ~${r.priorityKhz} kHz`
                  : `Standby (${pc.priorityKeys.length} keys)`;
              })()}
              mono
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
