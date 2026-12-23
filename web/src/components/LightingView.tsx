import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  LIBHMK_LIMITS,
  RGB_BASE_MODES,
  RGB_FX_TYPES,
  computeRgbIndicatorsFlags,
  type LibhmkRgbGlobalState,
  type LibhmkRgbIndicators,
  type LibhmkRgbLayer,
  type RgbColor,
} from '@/hid';
import { formatKeycode } from '@/data/keycodes';
import { KEYS_61, KEY_COUNT } from '@/layout/keys61';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from '@/components/Keyboard61';
import { Icon, type IconName } from '@/components/Icon';
import { Button, CapsLabel, HelpDot, InfoBox, Select, StatusPill, Switch } from '@/components/ui';
import { ColorPicker } from './lighting/ColorPicker';
import {
  RGB_BLEND_MODES,
  RGB_DIRS,
  RGB_PRESETS,
  buildRgbPresetConfig,
  createRgbRuntimeState,
  evaluateRgbFrame,
  isFnKeyMapped,
  rgbToHex,
  triggerPreviewRipple,
  type IndicatorPreviewMode,
  type RgbTriple,
} from './lighting/rgbEngine';

type StudioSelection =
  | { kind: 'base' }
  | { kind: 'layer'; index: number }
  | { kind: 'indicators' };

type ColorSlot =
  | { kind: 'baseA' }
  | { kind: 'baseB' }
  | { kind: 'paintBrush' }
  | { kind: 'layerA' }
  | { kind: 'layerB' }
  | { kind: 'indCaps' }
  | { kind: 'indFn'; layerIdx: 0 | 1 | 2 }
  | { kind: 'indNav' }
  | { kind: 'indFkey' }
  | { kind: 'indMedia' }
  | { kind: 'indSys' };

const BASE_GRID_ITEMS: readonly { id: number; label: string; icon: IconName }[] = [
  { id: 0, label: 'Off', icon: 'fx-off' },
  { id: 1, label: 'Solid', icon: 'fx-static' },
  { id: 2, label: 'Gradient', icon: 'fx-wave' },
  { id: 3, label: 'Per-Key', icon: 'fx-custom' },
];

const FX_GRID_ITEMS: readonly { id: number; label: string; icon: IconName }[] = [
  { id: 0, label: 'Off', icon: 'fx-off' },
  { id: 1, label: 'Rainbow', icon: 'fx-cycle' },
  { id: 2, label: 'Dual Wave', icon: 'fx-wave' },
  { id: 3, label: 'Breathing', icon: 'fx-breath' },
  { id: 4, label: 'Reactive', icon: 'fx-reactive' },
  { id: 5, label: 'Shockwave', icon: 'fx-wave' },
  { id: 6, label: 'RT Glow', icon: 'fx-reactive' },
];

const EMPTY_LAYER: LibhmkRgbLayer = {
  fxType: 0,
  blend: 0,
  dir: 0,
  speed: 0,
  width: 0,
  opacity: 0,
  colorA: { r: 0, g: 0, b: 0 },
  colorB: { r: 0, g: 0, b: 0 },
};

function isIndicatorSlot(slot: ColorSlot): boolean {
  return (
    slot.kind === 'indCaps' ||
    slot.kind === 'indFn' ||
    slot.kind === 'indNav' ||
    slot.kind === 'indFkey' ||
    slot.kind === 'indMedia' ||
    slot.kind === 'indSys'
  );
}

function slotKey(slot: ColorSlot): string {
  return slot.kind === 'indFn' ? `indFn-${slot.layerIdx}` : slot.kind;
}

function indicatorSlotLabel(slot: ColorSlot): string {
  switch (slot.kind) {
    case 'indCaps':
      return 'Caps Lock';
    case 'indFn':
      return `Fn ${slot.layerIdx + 1}`;
    case 'indNav':
      return 'Arrows / Nav';
    case 'indFkey':
      return 'F-Keys';
    case 'indMedia':
      return 'Media';
    case 'indSys':
      return 'Profiles / Sys';
    default:
      return 'Indicator';
  }
}

function shortFxName(fxType: number): string {
  return RGB_FX_TYPES.find((f) => f.id === fxType)?.name ?? 'Off';
}

function ColorChipButton({
  label,
  color,
  active,
  onClick,
  className = '',
}: {
  label: string;
  color: RgbColor;
  active: boolean;
  onClick: () => void;
  className?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex items-center gap-2 h-8 px-2.5 rounded-lg border text-[12px] transition-colors cursor-pointer min-w-0 ${
        active
          ? 'bg-[#191F2A] border-accent text-ink font-semibold'
          : 'bg-[#12161E] border-[#1E2430] text-body hover:border-[#2C3445] hover:text-ink'
      } ${className}`}
    >
      <span
        className="h-3 w-3 shrink-0 rounded-full border border-white/20"
        style={{ backgroundColor: rgbToHex(color) }}
      />
      <span className="truncate">{label}</span>
    </button>
  );
}

function PercentSliderRow({
  label,
  ariaLabel,
  valueByte,
  maxByte = 255,
  disabled = false,
  compact = false,
  onChangeByte,
}: {
  label?: string;
  ariaLabel: string;
  valueByte: number;
  maxByte?: number;
  disabled?: boolean;
  compact?: boolean;
  onChangeByte: (nextByte: number) => void;
}) {
  const pct = Math.round((valueByte / 255) * 100);
  const maxPct = Math.round((maxByte / 255) * 100);
  return (
    <div className="flex items-center gap-2.5 w-full min-w-0">
      {label && <span className="w-12 shrink-0 text-[11.5px] text-body">{label}</span>}
      <input
        type="range"
        min={0}
        max={maxByte}
        value={Math.min(valueByte, maxByte)}
        disabled={disabled}
        aria-label={ariaLabel}
        onChange={(e) => onChangeByte(Number(e.target.value))}
        className="flex-1 min-w-0 w-0 accent-[var(--accent)] cursor-pointer disabled:opacity-40"
      />
      <div
        className={`flex items-center justify-between w-[62px] ${
          compact ? 'h-7' : 'h-8'
        } px-2 rounded-md border border-[#1E2430] bg-[#0D1017] font-mono text-[11.5px] text-ink shrink-0`}
      >
        <span className="tabular-nums">{Math.min(pct, maxPct)}</span>
        <span className="text-muted">%</span>
      </div>
    </div>
  );
}

export function LightingView() {
  const {
    draft,
    dirtyKeys,
    mutateDraft,
    selectedKeys,
    handleKeyClick,
    selectAllKeys,
    selectWasdKeys,
    clearKeySelection,
    localPrefs,
    boardFinish,
    accentHex,
    demoKeyPressStart,
    demoKeyPressEnd,
    addToast,
  } = useStudio();
  const { depthsMm } = useTelemetry();

  const [studioSel, setStudioSel] = useState<StudioSelection>({ kind: 'base' });
  const [colorSlot, setColorSlot] = useState<ColorSlot>({ kind: 'baseA' });
  const [paintBrush, setPaintBrush] = useState<RgbColor>({ r: 0xf3, g: 0xd6, b: 0x60 });
  const [indPreview, setIndPreview] = useState<IndicatorPreviewMode>({ kind: 'off' });
  const [lastLayerFx, setLastLayerFx] = useState<Record<number, number>>({});
  const [animatedFrame, setAnimatedFrame] = useState<{
    colors: RgbTriple[];
    brightnessFrac: number;
  }>(() => ({
    colors: Array.from({ length: KEY_COUNT }, () => [0, 0, 0] as const),
    brightnessFrac: 0.65,
  }));

  const [prefersReducedMotion, setPrefersReducedMotion] = useState<boolean>(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  });

  useEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onChange = () => setPrefersReducedMotion(mq.matches);
    setPrefersReducedMotion(mq.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  const hasActiveFxLayer = Boolean(
    draft?.rgb &&
      !draft.rgb.tachyonMode &&
      draft.rgbLayers.some((l) => l.fxType !== 0 && l.opacity > 0),
  );
  const shouldAnimate = !prefersReducedMotion && hasActiveFxLayer;

  const runtimeRef = useRef(createRgbRuntimeState());
  const evalInputsRef = useRef({
    draft,
    depthsMm,
    perKeyTravelMm: localPrefs.switchTravelMm,
    indPreview,
    studioSel,
  });
  evalInputsRef.current = {
    draft,
    depthsMm,
    perKeyTravelMm: localPrefs.switchTravelMm,
    indPreview,
    studioSel,
  };

  // Run requestAnimationFrame RGB evaluator ONLY when !tachyonMode, !prefersReducedMotion,
  // and at least one animated/reactive FX layer is enabled.
  useEffect(() => {
    if (!shouldAnimate) return;
    let rafId = 0;
    let lastEmit = 0;

    const tick = (nowMs: number) => {
      const cur = evalInputsRef.current;
      const st = cur.draft;
      if (st?.rgb) {
        if (nowMs - lastEmit >= 32) {
          lastEmit = nowMs;
          const activePreview: IndicatorPreviewMode =
            cur.studioSel.kind === 'indicators' ? cur.indPreview : { kind: 'off' };
          const result = evaluateRgbFrame(runtimeRef.current, {
            rgb: st.rgb,
            layers: st.rgbLayers,
            perKey: st.rgbPerKey,
            indicators: st.indicators,
            keymaps: st.keymaps,
            advancedKeys: st.advancedKeys,
            profile: st.profile,
            depthsMm: cur.depthsMm,
            perKeyTravelMm: cur.perKeyTravelMm,
            indicatorPreview: activePreview,
            nowMs,
          });
          setAnimatedFrame(result);
        }
      }
      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => {
      window.cancelAnimationFrame(rafId);
    };
  }, [shouldAnimate]);

  // Compute static frames via useMemo whenever RAF animation is disabled (Tachyon, static base, or reduced motion)
  const staticFrame = useMemo<{ colors: RgbTriple[]; brightnessFrac: number }>(() => {
    if (shouldAnimate || !draft?.rgb) {
      return {
        colors: Array.from({ length: KEY_COUNT }, () => [0, 0, 0] as const),
        brightnessFrac: 0.65,
      };
    }
    const activePreview: IndicatorPreviewMode =
      studioSel.kind === 'indicators' ? indPreview : { kind: 'off' };
    return evaluateRgbFrame(runtimeRef.current, {
      rgb: draft.rgb,
      layers: draft.rgbLayers,
      perKey: draft.rgbPerKey,
      indicators: draft.indicators,
      keymaps: draft.keymaps,
      advancedKeys: draft.advancedKeys,
      profile: draft.profile,
      depthsMm,
      perKeyTravelMm: localPrefs.switchTravelMm,
      indicatorPreview: activePreview,
      nowMs: 0,
    });
  }, [
    shouldAnimate,
    draft?.rgb,
    draft?.rgbLayers,
    draft?.rgbPerKey,
    draft?.indicators,
    draft?.keymaps,
    draft?.advancedKeys,
    draft?.profile,
    depthsMm,
    localPrefs.switchTravelMm,
    indPreview,
    studioSel,
  ]);

  const previewFrame = shouldAnimate ? animatedFrame : staticFrame;

  const rgb = draft?.rgb ?? null;
  const layers = draft?.rgbLayers ?? [];
  const perKey = draft?.rgbPerKey ?? [];
  const indicators = draft?.indicators ?? null;

  const activeLayerIdx = studioSel.kind === 'layer' ? studioSel.index : 0;
  const activeLayer: LibhmkRgbLayer = layers[activeLayerIdx] ?? EMPTY_LAYER;

  const updateRgbState = useCallback(
    (
      updater: (prev: LibhmkRgbGlobalState) => LibhmkRgbGlobalState,
      label: string,
      mergeIntoLast = false,
    ) => {
      mutateDraft(
        (d) => {
          if (!d.rgb) return;
          d.rgb = updater({ ...d.rgb });
        },
        label,
        { mergeIntoLast },
      );
    },
    [mutateDraft],
  );

  const updateLayer = useCallback(
    (
      index: number,
      updater: (prev: LibhmkRgbLayer) => LibhmkRgbLayer,
      label: string,
      mergeIntoLast = false,
    ) => {
      mutateDraft(
        (d) => {
          if (index < 0 || index >= d.rgbLayers.length) return;
          d.rgbLayers[index] = updater({ ...d.rgbLayers[index] });
          if (d.rgb) d.rgb.presetId = 0xff;
        },
        label,
        { mergeIntoLast },
      );
    },
    [mutateDraft],
  );

  const updateIndicators = useCallback(
    (
      updater: (prev: LibhmkRgbIndicators) => LibhmkRgbIndicators,
      label: string,
      mergeIntoLast = false,
    ) => {
      mutateDraft(
        (d) => {
          if (!d.indicators) return;
          const next = updater({
            ...d.indicators,
            fnLayerColors: [
              { ...d.indicators.fnLayerColors[0] },
              { ...d.indicators.fnLayerColors[1] },
              { ...d.indicators.fnLayerColors[2] },
            ],
          });
          next.flags = computeRgbIndicatorsFlags(next);
          d.indicators = next;
        },
        label,
        { mergeIntoLast },
      );
    },
    [mutateDraft],
  );

  const applyPreset = useCallback(
    (presetId: number) => {
      if (!rgb) return;
      const built = buildRgbPresetConfig(presetId, rgb.brightnessUnlock);
      if (!built) return;
      const meta = RGB_PRESETS.find((p) => p.id === presetId);
      mutateDraft(
        (d) => {
          d.rgb = built.state;
          d.rgbLayers = built.layers;
        },
        `Lighting preset: ${meta?.shortName ?? `#${presetId}`}`,
      );
    },
    [mutateDraft, rgb],
  );

  const swapLayers = useCallback(
    (a: number, b: number) => {
      if (a < 0 || b < 0 || a >= LIBHMK_LIMITS.RGB_MAX_LAYERS || b >= LIBHMK_LIMITS.RGB_MAX_LAYERS) {
        return;
      }
      mutateDraft(
        (d) => {
          const tmp = d.rgbLayers[a];
          d.rgbLayers[a] = d.rgbLayers[b];
          d.rgbLayers[b] = tmp;
          if (d.rgb) d.rgb.presetId = 0xff;
        },
        `Reorder RGB Layer ${a + 1} and Layer ${b + 1}`,
      );
      setStudioSel({ kind: 'layer', index: b });
    },
    [mutateDraft],
  );

  const toggleLayerEnabled = useCallback(
    (idx: number) => {
      const cur = layers[idx];
      if (!cur) return;
      const isOn = cur.fxType !== 0 && cur.opacity > 0;
      if (isOn) {
        setLastLayerFx((prev) => ({ ...prev, [idx]: cur.fxType }));
        updateLayer(idx, (l) => ({ ...l, fxType: 0 }), `Disable RGB Layer ${idx + 1}`);
      } else {
        const restoreFx = lastLayerFx[idx] || (cur.fxType !== 0 ? cur.fxType : 1);
        updateLayer(
          idx,
          (l) => ({
            ...l,
            fxType: restoreFx,
            opacity: l.opacity > 0 ? l.opacity : 255,
            speed: l.speed > 0 ? l.speed : 96,
            width: l.width > 0 ? l.width : 128,
            colorA:
              l.colorA.r === 0 && l.colorA.g === 0 && l.colorA.b === 0
                ? { r: 0xff, g: 0xc4, b: 0x00 }
                : l.colorA,
            colorB:
              l.colorB.r === 0 && l.colorB.g === 0 && l.colorB.b === 0
                ? { r: 0xff, g: 0xff, b: 0xff }
                : l.colorB,
          }),
          `Enable RGB Layer ${idx + 1}`,
        );
      }
    },
    [lastLayerFx, layers, updateLayer],
  );

  const addEffectLayer = useCallback(() => {
    const emptyIdx = layers.findIndex((l) => l.fxType === 0);
    if (emptyIdx < 0) return;
    updateLayer(
      emptyIdx,
      (l) => ({
        ...l,
        fxType: 1,
        blend: 0,
        dir: 0,
        speed: 96,
        width: 160,
        opacity: 220,
        colorA: { r: 0xff, g: 0xc4, b: 0x00 },
        colorB: { r: 0x00, g: 0xd4, b: 0xff },
      }),
      `Add RGB Effect Layer ${emptyIdx + 1}`,
    );
    setStudioSel({ kind: 'layer', index: emptyIdx });
  }, [layers, updateLayer]);

  const paintSelectedKeys = useCallback(
    (col: RgbColor, label: string) => {
      if (selectedKeys.size === 0) return;
      const targets = Array.from(selectedKeys);
      mutateDraft((d) => {
        for (const k of targets) {
          if (k >= 0 && k < d.rgbPerKey.length) {
            d.rgbPerKey[k] = { ...col };
          }
        }
        if (d.rgb) {
          d.rgb.baseMode = 3;
          d.rgb.presetId = 0xff;
        }
      }, label);
    },
    [mutateDraft, selectedKeys],
  );

  const fillAllPerKey = useCallback(
    (col: RgbColor) => {
      mutateDraft((d) => {
        for (let k = 0; k < d.rgbPerKey.length; k++) {
          d.rgbPerKey[k] = { ...col };
        }
        if (d.rgb) {
          d.rgb.baseMode = 3;
          d.rgb.presetId = 0xff;
        }
      }, `Fill all keys ${rgbToHex(col)}`);
    },
    [mutateDraft],
  );

  // Build slot choices for the left Colours card (exact desktop parity)
  const slotChoices = useMemo(() => {
    const list: { slot: ColorSlot; label: string; fullLabel: string; color: RgbColor }[] = [];
    if (!rgb) return list;

    if (studioSel.kind === 'indicators') {
      if (indicators) {
        const indSlot: ColorSlot = isIndicatorSlot(colorSlot)
          ? colorSlot
          : { kind: 'indCaps' };
        let col = indicators.capsColor;
        if (indSlot.kind === 'indFn') col = indicators.fnLayerColors[indSlot.layerIdx];
        else if (indSlot.kind === 'indNav') col = indicators.groupNavColor;
        else if (indSlot.kind === 'indFkey') col = indicators.groupFkeyColor;
        else if (indSlot.kind === 'indMedia') col = indicators.groupMediaColor;
        else if (indSlot.kind === 'indSys') col = indicators.groupSysColor;
        const lbl = indicatorSlotLabel(indSlot);
        list.push({ slot: indSlot, label: lbl, fullLabel: `${lbl} Indicator`, color: col });
      }
      return list;
    }

    if (rgb.baseMode === 1) {
      list.push({
        slot: { kind: 'baseA' },
        label: 'Base',
        fullLabel: 'Base color',
        color: rgb.baseColorA,
      });
    } else if (rgb.baseMode === 2) {
      list.push({
        slot: { kind: 'baseA' },
        label: 'Base A',
        fullLabel: 'Base start A',
        color: rgb.baseColorA,
      });
      list.push({
        slot: { kind: 'baseB' },
        label: 'Base B',
        fullLabel: 'Base end B',
        color: rgb.baseColorB,
      });
    } else if (rgb.baseMode === 3) {
      list.push({
        slot: { kind: 'paintBrush' },
        label: 'Brush',
        fullLabel: 'Per-key brush',
        color: paintBrush,
      });
    }

    if (activeLayer.fxType !== 0 && activeLayer.fxType !== 1) {
      list.push({
        slot: { kind: 'layerA' },
        label: `L${activeLayerIdx + 1} A`,
        fullLabel: `Layer ${activeLayerIdx + 1} color A`,
        color: activeLayer.colorA,
      });
      list.push({
        slot: { kind: 'layerB' },
        label: `L${activeLayerIdx + 1} B`,
        fullLabel: `Layer ${activeLayerIdx + 1} color B`,
        color: activeLayer.colorB,
      });
    }
    return list;
  }, [activeLayer, activeLayerIdx, colorSlot, indicators, paintBrush, rgb, studioSel.kind]);

  const activeColorChoice = useMemo(() => {
    const k = slotKey(colorSlot);
    return slotChoices.find((c) => slotKey(c.slot) === k) ?? slotChoices[0] ?? null;
  }, [colorSlot, slotChoices]);

  const handlePickerColorChange = useCallback(
    (nextColor: RgbColor) => {
      if (!activeColorChoice) return;
      const sl = activeColorChoice.slot;
      switch (sl.kind) {
        case 'baseA':
          updateRgbState(
            (r) => ({
              ...r,
              baseColorA: nextColor,
              baseColorB: r.baseMode === 1 ? nextColor : r.baseColorB,
              presetId: 0xff,
            }),
            'Update base color A',
            true,
          );
          break;
        case 'baseB':
          updateRgbState(
            (r) => ({ ...r, baseColorB: nextColor, presetId: 0xff }),
            'Update base color B',
            true,
          );
          break;
        case 'paintBrush':
          setPaintBrush(nextColor);
          if (selectedKeys.size > 0 && rgb?.baseMode === 3) {
            const targets = Array.from(selectedKeys);
            mutateDraft(
              (d) => {
                for (const k of targets) {
                  if (k >= 0 && k < d.rgbPerKey.length) {
                    d.rgbPerKey[k] = { ...nextColor };
                  }
                }
                if (d.rgb) d.rgb.presetId = 0xff;
              },
              `Paint ${targets.length} key(s)`,
              { mergeIntoLast: true },
            );
          }
          break;
        case 'layerA':
          updateLayer(
            activeLayerIdx,
            (l) => ({ ...l, colorA: nextColor }),
            `Update Layer ${activeLayerIdx + 1} color A`,
            true,
          );
          break;
        case 'layerB':
          updateLayer(
            activeLayerIdx,
            (l) => ({ ...l, colorB: nextColor }),
            `Update Layer ${activeLayerIdx + 1} color B`,
            true,
          );
          break;
        case 'indCaps':
          updateIndicators(
            (i) => ({ ...i, capsColor: nextColor }),
            'Update Caps Lock indicator color',
            true,
          );
          break;
        case 'indFn':
          updateIndicators(
            (i) => {
              const fnCols: [RgbColor, RgbColor, RgbColor] = [
                { ...i.fnLayerColors[0] },
                { ...i.fnLayerColors[1] },
                { ...i.fnLayerColors[2] },
              ];
              fnCols[sl.layerIdx] = nextColor;
              return { ...i, fnLayerColors: fnCols };
            },
            `Update Fn ${sl.layerIdx + 1} indicator color`,
            true,
          );
          break;
        case 'indNav':
          updateIndicators(
            (i) => ({ ...i, groupNavColor: nextColor }),
            'Update Arrows/Nav indicator color',
            true,
          );
          break;
        case 'indFkey':
          updateIndicators(
            (i) => ({ ...i, groupFkeyColor: nextColor }),
            'Update F-Keys indicator color',
            true,
          );
          break;
        case 'indMedia':
          updateIndicators(
            (i) => ({ ...i, groupMediaColor: nextColor }),
            'Update Media indicator color',
            true,
          );
          break;
        case 'indSys':
          updateIndicators(
            (i) => ({ ...i, groupSysColor: nextColor }),
            'Update Profiles/Sys indicator color',
            true,
          );
          break;
      }
    },
    [
      activeColorChoice,
      activeLayerIdx,
      mutateDraft,
      rgb?.baseMode,
      selectedKeys,
      updateIndicators,
      updateLayer,
      updateRgbState,
    ],
  );

  // During v2.09 Indicator Fn preview, show mapped Fn legends right on the keycaps
  const keyboardMeta = useMemo<readonly (KeyVisualMeta | undefined)[] | undefined>(() => {
    if (!draft) return undefined;
    if (studioSel.kind === 'indicators' && indPreview.kind === 'fn') {
      const layer = indPreview.layer;
      return KEYS_61.map((k) => {
        const mapped = isFnKeyMapped(draft.keymaps, draft.advancedKeys, layer, k.index);
        if (!mapped) return undefined;
        const kc = draft.keymaps[layer]?.[k.index] ?? 0;
        if (kc === 0 || kc === 1 || kc === 0xd4) return undefined;
        return {
          centerLabel: formatKeycode(kc, { compact: true, wide: k.width >= 2 }),
        };
      });
    }
    return undefined;
  }, [draft, indPreview, studioSel.kind]);

  if (!draft || !rgb) {
    return (
      <div className="rounded-xl border border-[#1E2430] bg-[#12161E] p-5">
        <div className="text-[15px] font-semibold text-ink">Lighting</div>
        <p className="mt-2 text-[13px] text-muted">
          Connect MAD60 HE V2 running LeiifaMLv2 or enter Demo mode to configure layered RGB
          lighting and smart indicators.
        </p>
      </div>
    );
  }

  const maxBrightnessByte = rgb.brightnessUnlock ? 255 : LIBHMK_LIMITS.RGB_SOFT_CAP;
  const activePresetMeta = RGB_PRESETS.find((p) => p.id === rgb.presetId);
  const presetOptions = [
    ...(!activePresetMeta ? [{ value: 'custom', label: 'Custom' }] : []),
    ...RGB_PRESETS.map((p) => ({ value: String(p.id), label: p.shortName })),
  ];
  const canEyedrop =
    studioSel.kind !== 'indicators' &&
    rgb.baseMode === 3 &&
    selectedKeys.size > 0;
  const hasEmptyLayerSlot = layers.some((l) => l.fxType === 0);

  const indStatusSub = !indicators
    ? 'v2.09+ only'
    : indicators.fnEnabled && indicators.smartGroups
    ? 'Smart Groups'
    : indicators.fnEnabled
    ? 'Layer Color'
    : indicators.capsEnabled
    ? 'Caps Lock'
    : 'Off';
  const indActiveDot = Boolean(indicators && (indicators.capsEnabled || indicators.fnEnabled));

  return (
    <div className="flex flex-col gap-4">
      {/* Floating Keyboard Directly on #0D0F13 Canvas (exact desktop-real-lighting.png parity) */}
      <div className="w-full max-w-[880px] mx-auto pt-1">
        <Keyboard61
          mode="lighting"
          finish={boardFinish}
          accentHex={accentHex}
          depthsMm={depthsMm}
          perKeyTravelMm={localPrefs.switchTravelMm}
          keyMeta={keyboardMeta}
          selectedKeys={selectedKeys}
          dirtyKeys={dirtyKeys}
          onKeyClick={(idx, mods) => {
            handleKeyClick(idx, mods);
            triggerPreviewRipple(runtimeRef.current, idx, performance.now());
          }}
          onKeyPressStart={(idx) => {
            demoKeyPressStart(idx);
            triggerPreviewRipple(runtimeRef.current, idx, performance.now());
          }}
          onKeyPressEnd={(idx) => demoKeyPressEnd(idx)}
          rgbColors={previewFrame.colors}
          rgbBrightness={previewFrame.brightnessFrac}
        />
      </div>

      {/* Exact Single-Line Desktop Section Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#1E2430] bg-[#12161E] px-4 py-2.5">
        <div className="flex items-center gap-2.5 min-w-0">
          <span className="text-[14px] font-semibold text-ink whitespace-nowrap">
            Lighting
          </span>
          <HelpDot title="Base layer, 4 stackable effect layers, and LeiifaMLv2 Caps Lock and Fn indicators. Click or press keys above to preview." />
          <span className="h-3.5 w-[1px] bg-[#242B38]" />
          <span className="text-[12.5px] text-muted truncate">
            {studioSel.kind === 'indicators' && indPreview.kind !== 'off'
              ? `Previewing ${indPreview.kind === 'caps' ? 'Caps Lock' : `Fn Layer ${indPreview.layer}`} indicator on the keyboard above`
              : rgb.tachyonMode
              ? 'Tachyon Mode active · static RGB stays lit for dark rooms & Hyper-Tachyon boosts chosen keys'
              : 'Select keys above to paint per-key colors'}
          </span>
          {prefersReducedMotion && (
            <span className="hidden sm:inline-flex items-center rounded-full border border-line bg-field px-2 py-0.5 text-[11px] font-medium text-muted shrink-0">
              Reduced motion active · static preview
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 text-[12px]">
          {selectedKeys.size > 0 && (
            <span className="mr-1 font-mono text-[11px] text-accent">
              {selectedKeys.size} selected
            </span>
          )}
          <button
            type="button"
            onClick={selectWasdKeys}
            className="px-2 py-0.5 rounded text-body hover:text-ink hover:bg-[#191F2A] transition-colors cursor-pointer"
          >
            WASD
          </button>
          <span className="h-3 w-[1px] bg-[#242B38]" />
          <button
            type="button"
            onClick={selectAllKeys}
            className="px-2 py-0.5 rounded text-body hover:text-ink hover:bg-[#191F2A] transition-colors cursor-pointer"
          >
            All
          </button>
          <button
            type="button"
            disabled={selectedKeys.size === 0}
            onClick={clearKeySelection}
            className="px-2 py-0.5 rounded text-muted hover:text-ink hover:bg-[#191F2A] disabled:opacity-35 transition-colors cursor-pointer disabled:cursor-default"
          >
            Clear
          </button>
        </div>
      </div>

      {/* Main Responsive Split: Colours + Effects (stacks cleanly on mobile/tablet, 12-col grid on xl) */}
      <div className="grid grid-cols-1 xl:grid-cols-12 items-stretch gap-4">
        {/* Left Card: Colours */}
        <div className="xl:col-span-4 rounded-xl border border-[#1E2430] bg-[#12161E] p-4 flex flex-col gap-3">
          <div className="text-[15px] font-semibold tracking-[-0.01em] text-ink">
            Colors
          </div>

          {/* Explicit Tethered Active-Slot Header Bar */}
          <div className="flex items-center justify-between gap-2 rounded-lg border border-line bg-[#0E1118] px-3 py-2">
            <div className="flex items-center gap-2 min-w-0">
              <span
                className="h-4 w-4 shrink-0 rounded-full border border-white/25"
                style={{
                  backgroundColor: activeColorChoice
                    ? rgbToHex(activeColorChoice.color)
                    : '#1E2430',
                }}
              />
              <span className="text-[12.5px] font-semibold text-ink truncate">
                {activeColorChoice
                  ? `Editing: ${activeColorChoice.fullLabel}`
                  : 'Editing: No active color'}
              </span>
            </div>
            {activeColorChoice && (
              <span className="font-mono text-[11px] text-muted shrink-0">
                {rgbToHex(activeColorChoice.color)}
              </span>
            )}
          </div>

          {slotChoices.length > 0 ? (
            <div className="flex flex-wrap gap-1.5">
              {slotChoices.map((ch) => {
                const isActive =
                  activeColorChoice !== null &&
                  slotKey(activeColorChoice.slot) === slotKey(ch.slot);
                return (
                  <button
                    key={slotKey(ch.slot)}
                    type="button"
                    onClick={() => setColorSlot(ch.slot)}
                    className={`flex flex-1 min-w-[74px] items-center justify-center gap-1.5 h-7 px-2 rounded-md border text-[11.5px] transition-colors cursor-pointer ${
                      isActive
                        ? 'bg-[#191F2A] border-accent text-ink font-semibold'
                        : 'bg-[#0E1118] border-[#1E2430] text-muted hover:text-ink'
                    }`}
                  >
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-full border border-white/25"
                      style={{ backgroundColor: rgbToHex(ch.color) }}
                    />
                    <span className="truncate">{ch.label}</span>
                  </button>
                );
              })}
            </div>
          ) : (
            <p className="text-[12px] text-muted">
              Select a base mode, an effect layer with colors, or an indicator color chip to edit.
            </p>
          )}

          <ColorPicker
            color={activeColorChoice?.color ?? paintBrush}
            disabled={!activeColorChoice}
            onChange={handlePickerColorChange}
            canEyedrop={canEyedrop}
            onEyedrop={() => {
              const firstSel = selectedKeys.values().next().value;
              if (typeof firstSel === 'number' && perKey[firstSel]) {
                const sampled = { ...perKey[firstSel] };
                setPaintBrush(sampled);
                setColorSlot({ kind: 'paintBrush' });
                addToast(
                  'ok',
                  `Sampled ${rgbToHex(sampled)} from ${KEYS_61[firstSel]?.shortLabel ?? `Key ${firstSel}`}`,
                );
              }
            }}
          />

          {/* Per-Key Paint Action Bar (only shown in Per-Key Base Mode) */}
          {studioSel.kind !== 'indicators' && rgb.baseMode === 3 && (
            <div className="pt-2.5 border-t border-[#1E2430] flex gap-1.5">
              <Button
                variant="primary"
                size="sm"
                className="flex-1"
                disabled={selectedKeys.size === 0}
                onClick={() =>
                  paintSelectedKeys(
                    paintBrush,
                    `Paint ${selectedKeys.size} key(s) ${rgbToHex(paintBrush)}`,
                  )
                }
              >
                Paint
              </Button>
              <Button
                variant="secondary"
                size="sm"
                className="flex-1"
                disabled={selectedKeys.size === 0}
                onClick={() =>
                  paintSelectedKeys(
                    { r: 0, g: 0, b: 0 },
                    `Turn off ${selectedKeys.size} key LED(s)`,
                  )
                }
              >
                Off
              </Button>
              <Button
                variant="secondary"
                size="sm"
                className="flex-1"
                onClick={() => fillAllPerKey(paintBrush)}
              >
                Fill all
              </Button>
            </div>
          )}
        </div>

        {/* Right Card: Effects */}
        <div className="xl:col-span-8 min-w-0 rounded-xl border border-[#1E2430] bg-[#12161E] p-4 flex flex-col gap-3.5">
          {/* Card Header + Inline Tachyon Toggle (exact desktop-real-lighting.png top row) */}
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <span className="text-[15px] font-semibold tracking-[-0.01em] text-ink">
                Effects
              </span>
              <HelpDot title="Stack up to 4 RGB effect layers over your base layer, or configure LeiifaMLv2 Caps Lock and Fn indicators." />
            </div>

            <div className="flex items-center gap-2">
              <HelpDot title="Tachyon Mode keeps static RGB lit for dark rooms while pausing animations, and automatically activates Hyper-Tachyon priority scanning (12–21 kHz) when enabled in Actuation." />
              <span className="text-[12.5px] text-muted select-none">Tachyon</span>
              <Switch
                checked={rgb.tachyonMode}
                label="Toggle Tachyon Mode"
                onChange={() =>
                  updateRgbState(
                    (r) => ({ ...r, tachyonMode: !r.tachyonMode, presetId: 0xff }),
                    `Tachyon Mode: ${!rgb.tachyonMode ? 'ON' : 'OFF'}`,
                  )
                }
              />
            </div>
          </div>

          {/* Presets + Global Brightness Row */}
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-5 items-end">
            <div className="flex flex-col gap-1.5">
              <CapsLabel>Presets</CapsLabel>
              <Select
                ariaLabel="Lighting preset"
                value={activePresetMeta ? String(activePresetMeta.id) : 'custom'}
                onChange={(val) => {
                  const n = Number(val);
                  if (!Number.isNaN(n)) applyPreset(n);
                }}
                options={presetOptions}
                className="w-full"
              />
            </div>

            <div className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5">
                  <CapsLabel>Global brightness</CapsLabel>
                  <HelpDot title="70% cap limits USB 5 V current draw and keeps magnetic sensors thermally steady. Click the badge to unlock 100% brightness." />
                </div>
                <button
                  type="button"
                  onClick={() =>
                    updateRgbState(
                      (r) => {
                        const nextUnlock = !r.brightnessUnlock;
                        return {
                          ...r,
                          brightnessUnlock: nextUnlock,
                          brightness:
                            !nextUnlock && r.brightness > LIBHMK_LIMITS.RGB_SOFT_CAP
                              ? LIBHMK_LIMITS.RGB_SOFT_CAP
                              : r.brightness,
                        };
                      },
                      `LED brightness cap: ${!rgb.brightnessUnlock ? '100% unlocked' : '70% cap'}`,
                    )
                  }
                  title="Click to switch between the 70% LED cap and 100% unlocked brightness"
                  className="cursor-pointer"
                >
                  <StatusPill
                    tone={rgb.brightnessUnlock ? 'warn' : 'ok'}
                    dot={false}
                    className="font-mono text-[11px] py-0 px-2"
                  >
                    {rgb.brightnessUnlock ? '100% unlocked' : '70% cap'}
                  </StatusPill>
                </button>
              </div>
              <div className="h-9 flex items-center">
                <PercentSliderRow
                  ariaLabel="LED brightness"
                  valueByte={rgb.brightness}
                  maxByte={maxBrightnessByte}
                  onChangeByte={(nextB) =>
                    updateRgbState(
                      (r) => ({ ...r, brightness: nextB }),
                      `Global RGB Brightness: ${Math.round((nextB / 255) * 100)}%`,
                      true,
                    )
                  }
                />
              </div>
            </div>
          </div>

          <div className="h-[1px] w-full bg-[#1E2430]" />

          {/* 3-Column Internal Studio Grid (clean responsive stacking on md/lg/xl) */}
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-[216px_minmax(0,1fr)_minmax(0,1.1fr)] gap-3.5 flex-1 min-h-0">
            {/* Internal Col 1: Base Layer / Effect Layers / Indicators */}
            <div className="md:col-span-2 lg:col-span-1 flex flex-col gap-1.5">
              <CapsLabel>Base layer</CapsLabel>
              <button
                type="button"
                onClick={() => {
                  setStudioSel({ kind: 'base' });
                  if (rgb.baseMode === 1 || rgb.baseMode === 2) setColorSlot({ kind: 'baseA' });
                  else if (rgb.baseMode === 3) setColorSlot({ kind: 'paintBrush' });
                }}
                className={`flex items-center gap-2 w-full h-9 px-2.5 rounded-lg border text-left transition-colors cursor-pointer ${
                  studioSel.kind === 'base'
                    ? 'bg-[#191F2A] border-accent text-ink font-semibold'
                    : 'bg-[#0E1118] border-[#1E2430] text-body hover:border-[#2C3445] hover:text-ink'
                }`}
              >
                <Icon
                  name={
                    rgb.baseMode === 0
                      ? 'fx-off'
                      : rgb.baseMode === 3
                      ? 'fx-custom'
                      : 'fx-static'
                  }
                  size={15}
                  className={studioSel.kind === 'base' ? 'text-accent' : 'text-muted'}
                />
                <span className="text-[12.5px] truncate flex-1">
                  {RGB_BASE_MODES.find((m) => m.id === rgb.baseMode)?.name ?? 'Off'}
                </span>
              </button>

              <div className="pt-1.5 flex items-center justify-between">
                <CapsLabel>Effect layers</CapsLabel>
                {hasEmptyLayerSlot && (
                  <button
                    type="button"
                    onClick={addEffectLayer}
                    className="text-[10.5px] font-semibold text-accent hover:underline cursor-pointer"
                  >
                    + Add
                  </button>
                )}
              </div>

              <div className="flex flex-col gap-1.5">
                {layers.map((layer, idx) => {
                  const selected =
                    studioSel.kind === 'layer' && studioSel.index === idx;
                  const isOn = layer.fxType !== 0 && layer.opacity > 0;
                  return (
                    <div
                      key={idx}
                      className={`group flex items-center gap-1 rounded-lg border px-2.5 py-1.5 transition-colors ${
                        selected
                          ? 'bg-[#191F2A] border-accent'
                          : 'bg-[#0E1118] border-[#1E2430] hover:border-[#2C3445]'
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => {
                          setStudioSel({ kind: 'layer', index: idx });
                          if (layer.fxType !== 0 && layer.fxType !== 1) {
                            setColorSlot({ kind: 'layerA' });
                          }
                        }}
                        className="flex flex-col min-w-0 flex-1 text-left cursor-pointer"
                      >
                        <span
                          className={`text-[12px] font-semibold leading-tight ${
                            selected ? 'text-accent' : 'text-ink'
                          }`}
                        >
                          Layer {idx + 1}
                        </span>
                        <span className="text-[10.5px] text-muted truncate">
                          {shortFxName(layer.fxType)}
                        </span>
                      </button>

                      {/* Reorder Up/Down (always visible on active layer row, >= 28px targets) */}
                      <div
                        className={`flex items-center gap-0.5 shrink-0 transition-opacity ${
                          selected
                            ? 'opacity-100'
                            : 'opacity-70 group-hover:opacity-100 focus-within:opacity-100'
                        }`}
                      >
                        <button
                          type="button"
                          disabled={idx === 0}
                          title="Move layer up"
                          aria-label={`Move Layer ${idx + 1} up`}
                          onClick={() => swapLayers(idx, idx - 1)}
                          className="h-7 w-7 flex items-center justify-center rounded-md text-muted hover:text-ink hover:bg-[#191F2A] disabled:opacity-25 cursor-pointer disabled:cursor-default focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
                        >
                          <Icon name="chev-up" size={12} />
                        </button>
                        <button
                          type="button"
                          disabled={idx === layers.length - 1}
                          title="Move layer down"
                          aria-label={`Move Layer ${idx + 1} down`}
                          onClick={() => swapLayers(idx, idx + 1)}
                          className="h-7 w-7 flex items-center justify-center rounded-md text-muted hover:text-ink hover:bg-[#191F2A] disabled:opacity-25 cursor-pointer disabled:cursor-default focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
                        >
                          <Icon name="chev-down" size={12} />
                        </button>
                      </div>

                      {/* Accessible Layer Active Toggle */}
                      <button
                        type="button"
                        title={isOn ? 'Disable layer' : 'Enable layer'}
                        aria-label={`Toggle layer ${idx + 1}`}
                        aria-pressed={isOn}
                        onClick={() => toggleLayerEnabled(idx)}
                        className={`h-7 px-1.5 shrink-0 inline-flex items-center gap-1 rounded-md border text-[10px] font-semibold transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent ${
                          isOn
                            ? 'border-ok-border bg-ok-bg text-ok'
                            : 'border-line-subtle bg-field text-muted hover:text-ink'
                        }`}
                      >
                        <span
                          aria-hidden="true"
                          className={`h-1.5 w-1.5 rounded-full ${
                            isOn ? 'bg-ok' : 'bg-faint'
                          }`}
                        />
                        <span>{isOn ? 'ON' : 'OFF'}</span>
                      </button>
                    </div>
                  );
                })}
              </div>

              <div className="pt-1.5">
                <CapsLabel>Indicators</CapsLabel>
              </div>
              <button
                type="button"
                onClick={() => {
                  setStudioSel({ kind: 'indicators' });
                  if (indicators) {
                    if (!isIndicatorSlot(colorSlot)) {
                      setColorSlot(
                        indicators.fnEnabled
                          ? { kind: 'indFn', layerIdx: 0 }
                          : { kind: 'indCaps' },
                      );
                    }
                    if (indPreview.kind === 'off') {
                      setIndPreview(
                        indicators.fnEnabled ? { kind: 'fn', layer: 1 } : { kind: 'caps' },
                      );
                    }
                  }
                }}
                className={`flex items-center justify-between gap-2 w-full px-2.5 py-2 rounded-lg border text-left transition-colors cursor-pointer ${
                  studioSel.kind === 'indicators'
                    ? 'bg-[#191F2A] border-accent'
                    : 'bg-[#0E1118] border-[#1E2430] hover:border-[#2C3445]'
                }`}
              >
                <div className="flex flex-col min-w-0">
                  <span
                    className={`text-[12px] font-semibold leading-tight ${
                      studioSel.kind === 'indicators' ? 'text-accent' : 'text-ink'
                    }`}
                  >
                    Caps & Fn
                  </span>
                  <span className="text-[10.5px] text-muted truncate">
                    {indStatusSub}
                  </span>
                </div>
                <span
                  className={`inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[10px] font-semibold shrink-0 ${
                    indActiveDot ? 'bg-ok-bg text-ok' : 'bg-field text-muted'
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`h-1.5 w-1.5 rounded-full ${
                      indActiveDot ? 'bg-ok' : 'bg-faint'
                    }`}
                  />
                  <span>{indActiveDot ? 'ON' : 'OFF'}</span>
                </span>
              </button>
            </div>

            {/* Internal Cols 2 & 3: Indicators OR Effect Selection + Parameters */}
            {studioSel.kind === 'indicators' ? (
              indicators ? (
                <div className="md:col-span-2 lg:col-span-2 min-w-0 grid grid-cols-1 md:grid-cols-2 gap-3.5">
                  {/* Indicator Options */}
                  <div className="flex flex-col gap-2">
                    <div className="flex items-center gap-1.5">
                      <CapsLabel>Indicator options</CapsLabel>
                      <HelpDot title="LeiifaMLv2 indicators light Caps Lock and active Fn layer bindings directly on the keyboard." />
                    </div>
                    <div className="flex flex-col gap-2.5 flex-1 rounded-xl border border-[#1E2430] bg-[#0E1118] p-3">
                      {/* Live Board Preview Simulator */}
                      <div className="flex flex-col gap-1.5 pb-2 border-b border-[#1E2430]">
                        <div className="flex items-center justify-between">
                          <CapsLabel>Board preview</CapsLabel>
                          <span className="text-[11px] text-muted">
                            {indPreview.kind === 'off' ? 'Normal' : 'Previewing'}
                          </span>
                        </div>
                        <div className="grid grid-cols-5 gap-1 rounded-md border border-[#1E2430] bg-[#12161E] p-0.5">
                          {(
                            [
                              { label: 'Live', mode: { kind: 'off' } },
                              { label: 'Caps', mode: { kind: 'caps' } },
                              { label: 'Fn 1', mode: { kind: 'fn', layer: 1 } },
                              { label: 'Fn 2', mode: { kind: 'fn', layer: 2 } },
                              { label: 'Fn 3', mode: { kind: 'fn', layer: 3 } },
                            ] as { label: string; mode: IndicatorPreviewMode }[]
                          ).map((item) => {
                            const active =
                              item.mode.kind === indPreview.kind &&
                              (item.mode.kind !== 'fn' ||
                                (indPreview.kind === 'fn' &&
                                  item.mode.layer === indPreview.layer));
                            return (
                              <button
                                key={item.label}
                                type="button"
                                onClick={() => setIndPreview(item.mode)}
                                className={`h-6 rounded text-[11px] font-semibold transition-colors cursor-pointer ${
                                  active
                                    ? 'bg-accent text-on-accent'
                                    : 'text-muted hover:bg-[#191F2A] hover:text-ink'
                                }`}
                              >
                                {item.label}
                              </button>
                            );
                          })}
                        </div>
                      </div>

                      <div className="flex flex-col divide-y divide-[#1E2430] text-[12.5px]">
                        <div className="flex items-center justify-between py-1.5">
                          <span className="text-ink">Caps Lock indicator</span>
                          <Switch
                            checked={indicators.capsEnabled}
                            label="Toggle Caps Lock indicator"
                            onChange={() =>
                              updateIndicators(
                                (i) => ({ ...i, capsEnabled: !i.capsEnabled }),
                                `Caps Lock Indicator: ${!indicators.capsEnabled ? 'ON' : 'OFF'}`,
                              )
                            }
                          />
                        </div>

                        <div className="flex items-center justify-between py-1.5">
                          <span className="text-ink">Fn layer highlights</span>
                          <Switch
                            checked={indicators.fnEnabled}
                            label="Toggle Fn layer highlights"
                            onChange={() =>
                              updateIndicators(
                                (i) => ({ ...i, fnEnabled: !i.fnEnabled }),
                                `Fn Layer Highlights: ${!indicators.fnEnabled ? 'ON' : 'OFF'}`,
                              )
                            }
                          />
                        </div>

                        <div className="flex items-center justify-between gap-2 py-2">
                          <span className={indicators.fnEnabled ? 'text-ink' : 'text-muted'}>
                            Fn style
                          </span>
                          <div className="flex gap-0.5 rounded-md border border-[#1E2430] bg-[#12161E] p-0.5">
                            {(
                              [
                                { smart: false, label: 'Layer color' },
                                { smart: true, label: 'Smart groups' },
                              ] as const
                            ).map((opt) => {
                              const active = indicators.smartGroups === opt.smart;
                              return (
                                <button
                                  key={opt.label}
                                  type="button"
                                  disabled={!indicators.fnEnabled}
                                  onClick={() =>
                                    updateIndicators(
                                      (i) => ({ ...i, smartGroups: opt.smart }),
                                      `Fn indicator style: ${opt.label}`,
                                    )
                                  }
                                  className={`px-2 py-0.5 rounded text-[11px] font-semibold transition-colors cursor-pointer disabled:opacity-40 ${
                                    active
                                      ? 'bg-accent text-on-accent'
                                      : 'text-muted hover:text-ink'
                                  }`}
                                >
                                  {opt.label}
                                </button>
                              );
                            })}
                          </div>
                        </div>

                        <div className="flex items-center justify-between py-1.5">
                          <span className={indicators.fnEnabled ? 'text-ink' : 'text-muted'}>
                            Dim unmapped keys
                          </span>
                          <Switch
                            checked={indicators.dimUnmapped}
                            disabled={!indicators.fnEnabled}
                            label="Toggle dim unmapped keys"
                            onChange={() =>
                              updateIndicators(
                                (i) => ({ ...i, dimUnmapped: !i.dimUnmapped }),
                                `Dim unmapped keys: ${!indicators.dimUnmapped ? 'ON' : 'OFF'}`,
                              )
                            }
                          />
                        </div>

                        {indicators.smartGroups && (
                          <div className="flex items-center justify-between py-1.5">
                            <span className={indicators.fnEnabled ? 'text-ink' : 'text-muted'}>
                              Active profile highlight
                            </span>
                            <Switch
                              checked={indicators.activeProfileHighlight}
                              disabled={!indicators.fnEnabled}
                              label="Toggle active profile highlight"
                              onChange={() =>
                                updateIndicators(
                                  (i) => ({
                                    ...i,
                                    activeProfileHighlight: !i.activeProfileHighlight,
                                  }),
                                  `Active profile highlight: ${!indicators.activeProfileHighlight ? 'ON' : 'OFF'}`,
                                )
                              }
                            />
                          </div>
                        )}

                        <div className="flex items-center justify-between py-1.5">
                          <span className="text-ink">Show in Tachyon Mode</span>
                          <Switch
                            checked={indicators.showInTachyon}
                            label="Toggle show indicators in Tachyon Mode"
                            onChange={() =>
                              updateIndicators(
                                (i) => ({ ...i, showInTachyon: !i.showInTachyon }),
                                `Show indicators in Tachyon Mode: ${!indicators.showInTachyon ? 'ON' : 'OFF'}`,
                              )
                            }
                          />
                        </div>
                      </div>

                      {rgb.tachyonMode && !indicators.showInTachyon && (
                        <InfoBox tone="warn" icon="warning" className="py-2 text-[11.5px]">
                          Tachyon Mode is on. Turn on <strong>Show in Tachyon Mode</strong> above to
                          keep indicators visible.
                        </InfoBox>
                      )}
                    </div>
                  </div>

                  {/* Indicator Colors */}
                  <div className="flex flex-col gap-2">
                    <CapsLabel>Indicator colors</CapsLabel>
                    <div className="flex flex-col gap-2.5 flex-1 rounded-xl border border-[#1E2430] bg-[#0E1118] p-3">
                      <CapsLabel>Caps Lock</CapsLabel>
                      <ColorChipButton
                        label="Caps Lock"
                        color={indicators.capsColor}
                        active={colorSlot.kind === 'indCaps'}
                        onClick={() => {
                          setColorSlot({ kind: 'indCaps' });
                          setIndPreview({ kind: 'caps' });
                        }}
                      />

                      <CapsLabel className="pt-1">Fn layers</CapsLabel>
                      <div className="grid grid-cols-3 gap-1.5">
                        {([0, 1, 2] as const).map((li) => (
                          <ColorChipButton
                            key={li}
                            label={`Fn ${li + 1}`}
                            color={indicators.fnLayerColors[li]}
                            active={
                              colorSlot.kind === 'indFn' && colorSlot.layerIdx === li
                            }
                            onClick={() => {
                              setColorSlot({ kind: 'indFn', layerIdx: li });
                              setIndPreview({ kind: 'fn', layer: (li + 1) as 1 | 2 | 3 });
                            }}
                          />
                        ))}
                      </div>

                      {indicators.smartGroups ? (
                        <>
                          <CapsLabel className="pt-1">Smart groups</CapsLabel>
                          <div className="grid grid-cols-2 gap-1.5">
                            <ColorChipButton
                              label="Arrows / Nav"
                              color={indicators.groupNavColor}
                              active={colorSlot.kind === 'indNav'}
                              onClick={() => setColorSlot({ kind: 'indNav' })}
                            />
                            <ColorChipButton
                              label="F-Keys"
                              color={indicators.groupFkeyColor}
                              active={colorSlot.kind === 'indFkey'}
                              onClick={() => setColorSlot({ kind: 'indFkey' })}
                            />
                            <ColorChipButton
                              label="Media"
                              color={indicators.groupMediaColor}
                              active={colorSlot.kind === 'indMedia'}
                              onClick={() => setColorSlot({ kind: 'indMedia' })}
                            />
                            <ColorChipButton
                              label="Profiles / Sys"
                              color={indicators.groupSysColor}
                              active={colorSlot.kind === 'indSys'}
                              onClick={() => setColorSlot({ kind: 'indSys' })}
                            />
                          </div>
                        </>
                      ) : (
                        <p className="text-[11.5px] text-muted pt-1 leading-relaxed">
                          Click any color chip to edit it on the left and preview live on the keyboard.
                        </p>
                      )}
                    </div>
                  </div>
                </div>
              ) : (
                <div className="md:col-span-2 lg:col-span-2 flex flex-col items-center justify-center gap-2 rounded-xl border border-[#1E2430] bg-[#0E1118] p-6 text-center">
                  <StatusPill tone="warn">LeiifaMLv2 v2.09+ required</StatusPill>
                  <p className="text-[13.5px] font-semibold text-ink">
                    Update to LeiifaMLv2 v2.14 to use Caps Lock and Fn indicators
                  </p>
                  <p className="text-[12px] text-muted max-w-md">
                    Open Firmware hub to update to LeiifaMLv2 v2.14. Your lighting layers and
                    profiles stay intact.
                  </p>
                </div>
              )
            ) : (
              /* Effect Selection + Effect Parameters */
              <div className="md:col-span-2 lg:col-span-2 min-w-0 grid grid-cols-1 md:grid-cols-2 gap-3.5">
                {/* Effect Selection */}
                <div className="flex flex-col gap-2 min-w-0">
                  <CapsLabel>Effect selection</CapsLabel>
                  <div className="flex-1 rounded-xl border border-[#1E2430] bg-[#0E1118] p-3">
                    {studioSel.kind === 'base' ? (
                      <div className="grid grid-cols-2 gap-2">
                        {BASE_GRID_ITEMS.map((item) => {
                          const active = rgb.baseMode === item.id;
                          return (
                            <button
                              key={item.id}
                              type="button"
                              onClick={() => {
                                updateRgbState(
                                  (r) => ({ ...r, baseMode: item.id, presetId: 0xff }),
                                  `RGB Base Mode: ${item.label}`,
                                );
                                if (item.id === 1 || item.id === 2) {
                                  setColorSlot({ kind: 'baseA' });
                                } else if (item.id === 3) {
                                  setColorSlot({ kind: 'paintBrush' });
                                }
                              }}
                              className={`flex items-center gap-2 h-9 px-3 rounded-lg text-[13px] transition-colors cursor-pointer ${
                                active
                                  ? 'bg-accent text-on-accent font-semibold'
                                  : 'bg-transparent text-ink font-medium hover:bg-[#191F2A]'
                              }`}
                            >
                              <Icon
                                name={item.icon}
                                size={15}
                                className={active ? 'text-on-accent' : 'text-body'}
                              />
                              <span className="truncate">{item.label}</span>
                            </button>
                          );
                        })}
                      </div>
                    ) : (
                      <div className="grid grid-cols-2 gap-2">
                        {FX_GRID_ITEMS.map((item) => {
                          const active = activeLayer.fxType === item.id;
                          return (
                            <button
                              key={item.id}
                              type="button"
                              onClick={() => {
                                updateLayer(
                                  activeLayerIdx,
                                  (prev) => {
                                    const next: LibhmkRgbLayer = {
                                      ...prev,
                                      fxType: item.id,
                                    };
                                    if (item.id !== 0) {
                                      if (next.opacity === 0) next.opacity = 255;
                                      if (next.speed === 0) next.speed = 96;
                                      if (next.width === 0) next.width = 128;
                                      if (
                                        next.colorA.r === 0 &&
                                        next.colorA.g === 0 &&
                                        next.colorA.b === 0 &&
                                        next.colorB.r === 0 &&
                                        next.colorB.g === 0 &&
                                        next.colorB.b === 0
                                      ) {
                                        next.colorA = { r: 0xff, g: 0xc4, b: 0x00 };
                                        next.colorB = { r: 0xff, g: 0xff, b: 0xff };
                                      }
                                    }
                                    return next;
                                  },
                                  `RGB Layer ${activeLayerIdx + 1}: ${item.label}`,
                                );
                                if (item.id !== 0 && item.id !== 1) {
                                  setColorSlot({ kind: 'layerA' });
                                }
                              }}
                              className={`flex items-center gap-2 h-9 px-3 rounded-lg text-[12.5px] transition-colors cursor-pointer ${
                                active
                                  ? 'bg-accent text-on-accent font-semibold'
                                  : 'bg-transparent text-ink font-medium hover:bg-[#191F2A]'
                              }`}
                            >
                              <Icon
                                name={item.icon}
                                size={15}
                                className={active ? 'text-on-accent' : 'text-body'}
                              />
                              <span className="truncate">{item.label}</span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                </div>

                {/* Effect Parameters */}
                <div className="flex flex-col gap-2 min-w-0">
                  <CapsLabel>Effect parameters</CapsLabel>
                  <div className="flex flex-col gap-3 flex-1 rounded-xl border border-[#1E2430] bg-[#0E1118] p-3">
                    {studioSel.kind === 'base' ? (
                      rgb.baseMode === 1 ? (
                        <>
                          <ColorChipButton
                            label="Base color"
                            color={rgb.baseColorA}
                            active={colorSlot.kind === 'baseA'}
                            onClick={() => setColorSlot({ kind: 'baseA' })}
                          />
                          <p className="text-[12px] text-muted">
                            Pick any color on the left.
                          </p>
                        </>
                      ) : rgb.baseMode === 2 ? (
                        <>
                          <div className="grid grid-cols-2 gap-2">
                            <ColorChipButton
                              label="Start A"
                              color={rgb.baseColorA}
                              active={colorSlot.kind === 'baseA'}
                              onClick={() => setColorSlot({ kind: 'baseA' })}
                            />
                            <ColorChipButton
                              label="End B"
                              color={rgb.baseColorB}
                              active={colorSlot.kind === 'baseB'}
                              onClick={() => setColorSlot({ kind: 'baseB' })}
                            />
                          </div>
                          <CapsLabel>Direction</CapsLabel>
                          <div className="grid grid-cols-3 gap-1.5">
                            {RGB_DIRS.map((d) => {
                              const active = rgb.baseDir === d.id;
                              return (
                                <button
                                  key={d.id}
                                  type="button"
                                  onClick={() =>
                                    updateRgbState(
                                      (r) => ({ ...r, baseDir: d.id, presetId: 0xff }),
                                      `Base Gradient Direction: ${d.short}`,
                                    )
                                  }
                                  className={`h-7 rounded text-[11px] font-semibold cursor-pointer transition-colors ${
                                    active
                                      ? 'bg-accent text-on-accent'
                                      : 'bg-[#12161E] text-body hover:text-ink border border-[#1E2430]'
                                  }`}
                                >
                                  {d.short}
                                </button>
                              );
                            })}
                          </div>
                        </>
                      ) : rgb.baseMode === 3 ? (
                        <>
                          <ColorChipButton
                            label="Brush"
                            color={paintBrush}
                            active={colorSlot.kind === 'paintBrush'}
                            onClick={() => setColorSlot({ kind: 'paintBrush' })}
                          />
                          <p className="text-[12px] text-muted leading-relaxed">
                            Select keys above and pick a color on the left to paint.
                          </p>
                        </>
                      ) : (
                        <div className="flex-1 flex flex-col items-center justify-center gap-1.5 rounded-lg border border-dashed border-[#242B38] p-4 text-center">
                          <Icon name="fx-off" size={18} className="text-muted" />
                          <p className="text-[12px] text-muted leading-relaxed">
                            Choose a base mode to configure color and direction.
                          </p>
                        </div>
                      )
                    ) : activeLayer.fxType !== 0 ? (
                      <>
                        <div className="flex flex-col gap-1.5">
                          <CapsLabel>Blend</CapsLabel>
                          <div className="grid grid-cols-4 gap-1">
                            {RGB_BLEND_MODES.map((b) => {
                              const active = activeLayer.blend === b.id;
                              return (
                                <button
                                  key={b.id}
                                  type="button"
                                  onClick={() =>
                                    updateLayer(
                                      activeLayerIdx,
                                      (l) => ({ ...l, blend: b.id }),
                                      `Layer ${activeLayerIdx + 1} Blend: ${b.name}`,
                                    )
                                  }
                                  className={`h-7 rounded text-[11px] font-semibold cursor-pointer transition-colors ${
                                    active
                                      ? 'bg-accent text-on-accent'
                                      : 'bg-[#12161E] text-body hover:text-ink border border-[#1E2430]'
                                  }`}
                                >
                                  {b.name}
                                </button>
                              );
                            })}
                          </div>
                        </div>

                        <PercentSliderRow
                          compact
                          label="Opacity"
                          ariaLabel={`Layer ${activeLayerIdx + 1} opacity`}
                          valueByte={activeLayer.opacity}
                          onChangeByte={(v) =>
                            updateLayer(
                              activeLayerIdx,
                              (l) => ({ ...l, opacity: v }),
                              `Layer ${activeLayerIdx + 1} Opacity`,
                              true,
                            )
                          }
                        />
                        <PercentSliderRow
                          compact
                          label="Speed"
                          ariaLabel={`Layer ${activeLayerIdx + 1} speed`}
                          valueByte={activeLayer.speed}
                          onChangeByte={(v) =>
                            updateLayer(
                              activeLayerIdx,
                              (l) => ({ ...l, speed: v }),
                              `Layer ${activeLayerIdx + 1} Speed`,
                              true,
                            )
                          }
                        />
                        <PercentSliderRow
                          compact
                          label="Width"
                          ariaLabel={`Layer ${activeLayerIdx + 1} width`}
                          valueByte={activeLayer.width}
                          onChangeByte={(v) =>
                            updateLayer(
                              activeLayerIdx,
                              (l) => ({ ...l, width: v }),
                              `Layer ${activeLayerIdx + 1} Width`,
                              true,
                            )
                          }
                        />

                        {(activeLayer.fxType === 1 ||
                          activeLayer.fxType === 2 ||
                          activeLayer.fxType === 5) && (
                          <div className="grid grid-cols-3 gap-1">
                            {RGB_DIRS.map((d) => {
                              const active = activeLayer.dir === d.id;
                              return (
                                <button
                                  key={d.id}
                                  type="button"
                                  onClick={() =>
                                    updateLayer(
                                      activeLayerIdx,
                                      (l) => ({ ...l, dir: d.id }),
                                      `Layer ${activeLayerIdx + 1} Direction: ${d.short}`,
                                    )
                                  }
                                  className={`h-6 rounded text-[10.5px] font-semibold cursor-pointer transition-colors ${
                                    active
                                      ? 'bg-accent text-on-accent'
                                      : 'bg-[#12161E] text-body hover:text-ink border border-[#1E2430]'
                                  }`}
                                >
                                  {d.short}
                                </button>
                              );
                            })}
                          </div>
                        )}

                        {activeLayer.fxType !== 1 && (
                          <div className="grid grid-cols-2 gap-2 pt-0.5">
                            <ColorChipButton
                              label={activeLayer.fxType === 6 ? 'Touch A' : 'Color A'}
                              color={activeLayer.colorA}
                              active={colorSlot.kind === 'layerA'}
                              onClick={() => setColorSlot({ kind: 'layerA' })}
                            />
                            <ColorChipButton
                              label={activeLayer.fxType === 6 ? 'Bottom B' : 'Color B'}
                              color={activeLayer.colorB}
                              active={colorSlot.kind === 'layerB'}
                              onClick={() => setColorSlot({ kind: 'layerB' })}
                            />
                          </div>
                        )}
                      </>
                    ) : (
                      <div className="flex-1 flex flex-col items-center justify-center gap-1.5 rounded-lg border border-dashed border-[#242B38] p-4 text-center">
                        <Icon name="fx-off" size={18} className="text-muted" />
                        <p className="text-[12px] text-muted leading-relaxed">
                          Choose an effect to configure blend, speed, and color.
                        </p>
                      </div>
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

export default LightingView;
