import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  LIBHMK_LIMITS,
  addFnLayer,
  deleteFnLayer,
} from '@/hid';
import {
  KC_NONE,
  KC_TRANSPARENT,
  KEYCODE_CATEGORIES,
  defaultMainKeycode,
  domCodeToLibhmkKeycode,
  formatKeycode,
  isBlockedLibhmkKeycode,
  searchKeycodes,
  type KeycodeCategory,
  type KeycodeEntry,
} from '@/data/keycodes';
import { KEYS_61 } from '@/layout/keys61';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from '@/components/Keyboard61';
import { Icon, type IconName } from '@/components/Icon';
import {
  Button,
  CapsLabel,
  HelpDot,
  InfoBox,
  StatusPill,
} from '@/components/ui';
import {
  MACRO_ACTION_PRESS,
  MACRO_ACTION_RELEASE,
  MACRO_ACTION_TAP,
  MAX_MACRO_DELAY_MS,
  STUDIO_REMAP_PRESETS,
  bindMacroToKey,
  countUsedMacroNodes,
  deleteBoundMacroSlot,
  getBoundMacrosOnLayer,
  keymapsEqual,
  layerHasBindings,
  readMacroChain,
  type MacroStep,
} from './remap/macroHelpers';

type RemapSubTab = 'remap' | 'macros';

const LAYER_LABELS = [
  'Main Layer',
  'Fn Layer 1',
  'Fn Layer 2',
  'Fn Layer 3',
] as const;

const LAYER_SHORT = ['L0', 'Fn1', 'Fn2', 'Fn3'] as const;

const DRAG_MIME = 'application/x-leiifa-keycode';

function categoryIcon(cat: KeycodeCategory): IconName {
  switch (cat) {
    case 'Basic':
      return 'cat-basic';
    case 'Modifiers':
      return 'cat-extended';
    case 'Navigation':
      return 'key-arrow-right';
    case 'Function':
      return 'preset-function';
    case 'Media':
      return 'media';
    case 'Mouse':
      return 'mouse';
    case 'Layer':
      return 'remap';
    case 'Macro':
      return 'advanced';
    default:
      return 'settings';
  }
}

function actionLabel(action: 1 | 2 | 3): { text: string; cls: string } {
  if (action === MACRO_ACTION_PRESS) {
    return { text: 'DOWN', cls: 'bg-ok-bg border-ok-border text-ok' };
  }
  if (action === MACRO_ACTION_RELEASE) {
    return { text: 'UP', cls: 'bg-[#172554]/60 border-[#3b82f6]/40 text-[#93c5fd]' };
  }
  return { text: 'TAP', cls: 'bg-[#191F2A] border-accent/50 text-accent' };
}

function KeycodeTile({
  item,
  draggable,
  disabled,
  onClick,
}: {
  item: KeycodeEntry;
  draggable: boolean;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      draggable={draggable && !disabled}
      disabled={disabled}
      title={`${item.label} (0x${item.code.toString(16).toUpperCase().padStart(2, '0')})${
        draggable ? ' · click to assign or drag onto a keycap' : ''
      }`}
      onDragStart={(e) => {
        if (!draggable || disabled) return;
        e.dataTransfer.setData(DRAG_MIME, String(item.code));
        e.dataTransfer.setData('text/plain', String(item.code));
        e.dataTransfer.effectAllowed = 'copy';
      }}
      onClick={onClick}
      className={`flex items-center justify-center gap-1 h-8 px-1.5 rounded-md border border-[#1E2430] bg-[#0E1118] text-[11.5px] font-medium text-ink transition-colors select-none min-w-0 ${
        disabled
          ? 'opacity-40 cursor-not-allowed'
          : 'cursor-pointer hover:border-accent hover:bg-[#191F2A] active:scale-[0.98]'
      }`}
    >
      {item.icon ? (
        <Icon name={item.icon} size={13} className="text-ink shrink-0" />
      ) : item.symbol ? (
        <span className="text-[11px] text-muted shrink-0">{item.symbol}</span>
      ) : null}
      <span className="truncate">{item.shortLabel}</span>
    </button>
  );
}

export function RemapMacrosView() {
  const {
    draft,
    diff,
    dirtyKeys,
    mutateDraft,
    selectedKeys,
    handleKeyClick,
    setSelectedKeys,
    selectAllKeys,
    clearKeySelection,
    boardFinish,
    accentHex,
    addToast,
  } = useStudio();
  const { depthsMm } = useTelemetry();

  const [subTab, setSubTab] = useState<RemapSubTab>('remap');
  const [activeLayer, setActiveLayer] = useState<number>(0);
  const [extraVisibleLayers, setExtraVisibleLayers] = useState<boolean[]>([
    true,
    false,
    false,
    false,
  ]);
  const [confirmDeleteLayer, setConfirmDeleteLayer] = useState<number | null>(null);
  const [confirmBaseFnPreset, setConfirmBaseFnPreset] = useState<boolean>(false);
  const [presetsOpen, setPresetsOpen] = useState<boolean>(false);

  const [searchQuery, setSearchQuery] = useState('');
  const [activeCategory, setActiveCategory] = useState<KeycodeCategory | 'All'>('All');

  // 128-Node Macro editor & live recorder state
  const [macroDraft, setMacroDraft] = useState<MacroStep[]>([]);
  const [lastClearedDraft, setLastClearedDraft] = useState<MacroStep[] | null>(null);
  const [confirmDeleteMacroSlot, setConfirmDeleteMacroSlot] = useState<number | null>(null);
  const [macroAddMode, setMacroAddMode] = useState<1 | 2 | 3>(MACRO_ACTION_TAP);
  const [macroDefaultDelay, setMacroDefaultDelay] = useState<number>(20);
  const [recording, setRecording] = useState<boolean>(false);
  const [recordRealDelays, setRecordRealDelays] = useState<boolean>(true);
  const lastRecordTsRef = useRef<number>(0);

  useEffect(() => {
    if (confirmDeleteMacroSlot === null) return;
    const id = window.setTimeout(() => setConfirmDeleteMacroSlot(null), 3500);
    return () => window.clearTimeout(id);
  }, [confirmDeleteMacroSlot]);

  const visibleLayers = useMemo(() => {
    if (!draft) return [0];
    const out: number[] = [];
    for (let l = 0; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
      if (
        l === 0 ||
        l === activeLayer ||
        extraVisibleLayers[l] ||
        layerHasBindings(draft.keymaps[l], l)
      ) {
        out.push(l);
      }
    }
    return out;
  }, [activeLayer, draft, extraVisibleLayers]);

  const nextHiddenLayer = useMemo(() => {
    for (let l = 1; l < LIBHMK_LIMITS.NUM_LAYERS; l++) {
      if (!visibleLayers.includes(l)) return l;
    }
    return null;
  }, [visibleLayers]);

  // Live Keyboard Macro Recorder (captures keydown & keyup while active)
  useEffect(() => {
    if (!recording) return;
    lastRecordTsRef.current = performance.now();

    const pushRecordedEvent = (domCode: string, action: 1 | 3) => {
      const kc = domCodeToLibhmkKeycode(domCode);
      if (kc === undefined || isBlockedLibhmkKeycode(kc)) return;
      const now = performance.now();
      const elapsed = Math.min(
        MAX_MACRO_DELAY_MS,
        Math.max(0, Math.round(now - lastRecordTsRef.current)),
      );
      lastRecordTsRef.current = now;

      setLastClearedDraft(null);
      setMacroDraft((prev) => {
        if (prev.length >= LIBHMK_LIMITS.NUM_MACRO_NODES) return prev;
        const next = prev.map((s) => ({ ...s }));
        if (next.length > 0 && recordRealDelays) {
          next[next.length - 1].delay = elapsed;
        }
        next.push({
          keycode: kc,
          action,
          delay: recordRealDelays ? 10 : macroDefaultDelay,
        });
        return next;
      });
    };

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      pushRecordedEvent(e.code, MACRO_ACTION_PRESS);
    };

    const onKeyUp = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      pushRecordedEvent(e.code, MACRO_ACTION_RELEASE);
    };

    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('keyup', onKeyUp, true);
    return () => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('keyup', onKeyUp, true);
    };
  }, [macroDefaultDelay, recordRealDelays, recording]);

  const assignKeycodeToKeys = useCallback(
    (targets: readonly number[], code: number) => {
      if (targets.length === 0 || isBlockedLibhmkKeycode(code)) return;
      mutateDraft(
        (d) => {
          const layerMap = d.keymaps[activeLayer];
          if (!layerMap) return;
          for (const k of targets) {
            if (k >= 0 && k < layerMap.length) {
              layerMap[k] = code;
            }
          }
        },
        `Remap ${LAYER_LABELS[activeLayer]}: ${
          targets.length === 1
            ? `${KEYS_61[targets[0]]?.shortLabel ?? `Key ${targets[0]}`} to ${formatKeycode(code)}`
            : `${targets.length} keys to ${formatKeycode(code)}`
        }`,
      );
    },
    [activeLayer, mutateDraft],
  );

  const handleKeyDrop = useCallback(
    (keyIndex: number, dt: DataTransfer) => {
      const raw = dt.getData(DRAG_MIME) || dt.getData('text/plain');
      const code = Number.parseInt(raw, 10);
      if (Number.isNaN(code) || code < 0 || code > 0xff || isBlockedLibhmkKeycode(code)) {
        return;
      }
      setSelectedKeys([keyIndex]);
      assignKeycodeToKeys([keyIndex], code);
    },
    [assignKeycodeToKeys, setSelectedKeys],
  );

  const handleAddFnLayer = useCallback(() => {
    if (nextHiddenLayer === null) return;
    const layerToAdd = nextHiddenLayer;
    mutateDraft((d) => {
      addFnLayer(d, layerToAdd);
    }, `Add ${LAYER_LABELS[layerToAdd]}`);
    setExtraVisibleLayers((prev) => {
      const next = [...prev];
      next[layerToAdd] = true;
      return next;
    });
    setActiveLayer(layerToAdd);
    setConfirmDeleteLayer(null);
  }, [mutateDraft, nextHiddenLayer]);

  const handleDeleteFnLayer = useCallback(
    (layerIdx: number) => {
      if (layerIdx <= 0 || !draft) return;
      const hasBinds = layerHasBindings(draft.keymaps[layerIdx], layerIdx);
      if (hasBinds && confirmDeleteLayer !== layerIdx) {
        setConfirmDeleteLayer(layerIdx);
        return;
      }
      setConfirmDeleteLayer(null);
      mutateDraft((d) => {
        deleteFnLayer(d, layerIdx);
      }, `Clear & remove ${LAYER_LABELS[layerIdx]}`);
      setExtraVisibleLayers((prev) => {
        const next = [...prev];
        next[layerIdx] = false;
        return next;
      });
      if (activeLayer === layerIdx) setActiveLayer(0);
    },
    [activeLayer, confirmDeleteLayer, draft, mutateDraft],
  );

  const handleBindMacroDraft = useCallback(() => {
    if (!draft) return;
    const selList = Array.from(selectedKeys);
    const targetKey = selList.length === 1 ? selList[0] : null;
    if (targetKey === null || targetKey < 0 || targetKey >= KEYS_61.length) {
      addToast('warn', 'Select a key first', 'Click 1 key on the keyboard above to bind this macro.');
      return;
    }
    const res = bindMacroToKey(
      draft.macros,
      draft.advancedKeys,
      activeLayer,
      targetKey,
      macroDraft,
    );
    if (!res.ok) {
      addToast('bad', 'Cannot bind macro', res.error);
      return;
    }
    mutateDraft((d) => {
      d.macros = res.macros;
      d.advancedKeys = res.advancedKeys;
    }, `Bind ${macroDraft.length}-step macro to ${KEYS_61[targetKey]?.shortLabel ?? `Key ${targetKey}`} (${LAYER_LABELS[activeLayer]})`);
    addToast(
      'ok',
      `Macro staged on ${KEYS_61[targetKey]?.shortLabel}`,
      `${macroDraft.length} step(s) bound on ${LAYER_LABELS[activeLayer]} (Slot #${res.slotIndex + 1}).`,
    );
  }, [activeLayer, addToast, draft, macroDraft, mutateDraft, selectedKeys]);

  const handleDeleteBoundMacro = useCallback(
    (slotIndex: number, keyIdx: number) => {
      if (!draft) return;
      const res = deleteBoundMacroSlot(draft.macros, draft.advancedKeys, slotIndex);
      mutateDraft((d) => {
        d.macros = res.macros;
        d.advancedKeys = res.advancedKeys;
      }, `Delete macro on ${KEYS_61[keyIdx]?.shortLabel ?? `Key ${keyIdx}`}`);
    },
    [draft, mutateDraft],
  );

  const paletteEntries = useMemo(() => {
    return searchKeycodes(searchQuery, activeCategory, {
      macroOnly: subTab === 'macros',
    });
  }, [activeCategory, searchQuery, subTab]);

  const boundMacrosOnLayer = useMemo(() => {
    if (!draft) return [];
    return getBoundMacrosOnLayer(draft.advancedKeys, draft.macros, activeLayer);
  }, [activeLayer, draft]);

  const usedNodes = useMemo(
    () => (draft ? countUsedMacroNodes(draft.macros) : 0),
    [draft],
  );

  const keyboardMeta = useMemo<readonly (KeyVisualMeta | undefined)[]>(() => {
    if (!draft) return [];
    const layerMap = draft.keymaps[activeLayer] ?? [];
    const macroKeySet = new Set(boundMacrosOnLayer.map((m) => m.keyIndex));

    return KEYS_61.map((k): KeyVisualMeta => {
      const code = layerMap[k.index] ?? KC_NONE;
      const isTrans = code === KC_TRANSPARENT;
      const isNone = code === KC_NONE;
      const hasMacro = macroKeySet.has(k.index);
      const isRemapped =
        !isTrans &&
        !isNone &&
        (activeLayer !== 0 || code !== defaultMainKeycode(k.index));
      const legend = isTrans
        ? '▽'
        : isNone
        ? '⊘'
        : formatKeycode(code, { compact: true, wide: k.width >= 2 });

      return {
        centerLabel: legend,
        cornerLabel:
          isRemapped && k.shortLabel !== legend ? k.shortLabel : undefined,
        dimmed: isTrans || isNone,
        highlighted: isRemapped || hasMacro,
        advBadge: hasMacro ? 'MAC' : undefined,
      };
    });
  }, [activeLayer, boundMacrosOnLayer, draft]);

  if (!draft) {
    return (
      <div className="rounded-xl border border-[#1E2430] bg-[#12161E] p-5">
        <div className="text-[15px] font-semibold text-ink">Remap &amp; macros</div>
        <p className="mt-2 text-[13px] text-muted">
          Connect MAD60 HE V2 running LeiifaMLv2 or enter Demo mode to remap keys and edit
          128-step macros.
        </p>
      </div>
    );
  }

  const curLayerMap = draft.keymaps[activeLayer] ?? [];
  const selectedList = Array.from(selectedKeys);
  const singleSelectedKey = selectedList.length === 1 ? selectedList[0] : null;
  const activePresetMeta = STUDIO_REMAP_PRESETS.find((p) =>
    keymapsEqual(curLayerMap, p.build()),
  );
  const budgetFrac = Math.min(1, usedNodes / LIBHMK_LIMITS.NUM_MACRO_NODES);
  const budgetWarn = budgetFrac > 0.85;

  const macroCategories = KEYCODE_CATEGORIES.filter(
    (c) => c !== 'Layer' && c !== 'Macro' && c !== 'Special',
  );
  const visibleCategories: readonly (KeycodeCategory | 'All')[] = [
    'All',
    ...(subTab === 'macros' ? macroCategories : KEYCODE_CATEGORIES.filter((c) => c !== 'Macro')),
  ];

  return (
    <div className="flex flex-col gap-4">
      {/* Floating Keyboard Directly on #0D0F13 Canvas (Zero Outer Box) */}
      <div className="w-full max-w-[880px] mx-auto pt-1">
        <Keyboard61
          mode="remap"
          finish={boardFinish}
          accentHex={accentHex}
          depthsMm={depthsMm}
          keyMeta={keyboardMeta}
          selectedKeys={selectedKeys}
          dirtyKeys={dirtyKeys}
          onKeyClick={handleKeyClick}
          onKeyDrop={subTab === 'remap' ? handleKeyDrop : undefined}
        />
      </div>

      {/* Exact Single-Line Desktop Section Bar with Layer Pills */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#1E2430] bg-[#12161E] px-4 py-2.5">
        <div className="flex items-center gap-2.5 min-w-0">
          <span className="text-[14px] font-semibold text-ink whitespace-nowrap">
            Remap &amp; macros
          </span>
          <HelpDot title="Edit 4 onboard keymap layers (Main and Fn1-Fn3) or bind 128-step hardware macros. Transparent keys fall through to Main Layer." />
          <span className="h-3.5 w-[1px] bg-[#242B38]" />
          <span className="text-[12.5px] text-muted truncate">
            {subTab === 'remap'
              ? 'Select keys above to rebind or drag from the palette.'
              : `Editing 128-step macros on ${LAYER_LABELS[activeLayer]}`}
          </span>
        </div>

        {/* Inline Layer Pills + Add/Delete Fn Layer + Selection Clear */}
        <div className="flex flex-wrap items-center gap-1.5">
          {visibleLayers.map((l) => {
            const isActive = l === activeLayer;
            const isDirty = diff.dirtyLayers[l];
            const isArmed = confirmDeleteLayer === l;
            return (
              <div
                key={l}
                className={`inline-flex items-center h-7 rounded-lg border transition-colors ${
                  isArmed
                    ? 'bg-bad-bg border-bad-border'
                    : isActive
                    ? 'bg-[#191F2A] border-accent'
                    : 'bg-[#0E1118] border-[#1E2430] hover:border-[#2C3445]'
                }`}
              >
                <button
                  type="button"
                  onClick={() => {
                    setActiveLayer(l);
                    setConfirmDeleteLayer(null);
                    setConfirmBaseFnPreset(false);
                  }}
                  className={`flex items-center gap-1.5 h-full px-2.5 text-[11.5px] cursor-pointer ${
                    isArmed
                      ? 'text-bad font-semibold'
                      : isActive
                      ? 'text-ink font-semibold'
                      : 'text-body hover:text-ink font-medium'
                  }`}
                >
                  <span>{isArmed ? 'Clear?' : LAYER_SHORT[l]}</span>
                  {isDirty && !isArmed && (
                    <span className="h-1.5 w-1.5 rounded-full bg-accent" />
                  )}
                </button>
                {l > 0 && (
                  <button
                    type="button"
                    title={isArmed ? 'Click again to clear & remove layer' : `Remove ${LAYER_LABELS[l]}`}
                    aria-label={`Delete ${LAYER_LABELS[l]}`}
                    onClick={() => handleDeleteFnLayer(l)}
                    className={`h-7 w-7 flex items-center justify-center rounded-r-lg transition-colors cursor-pointer ${
                      isArmed
                        ? 'bg-bad text-white'
                        : 'text-muted hover:text-bad'
                    }`}
                  >
                    <Icon name="close" size={11} />
                  </button>
                )}
              </div>
            );
          })}

          {nextHiddenLayer !== null && (
            <button
              type="button"
              onClick={handleAddFnLayer}
              className="h-7 px-2.5 rounded-lg border border-dashed border-[#2C3445] bg-[#0E1118] text-[11.5px] font-medium text-body hover:border-accent hover:text-ink transition-colors cursor-pointer"
            >
              + Fn
            </button>
          )}

          <span className="mx-1 h-3.5 w-[1px] bg-[#242B38]" />

          <button
            type="button"
            onClick={selectAllKeys}
            className="px-2 py-0.5 rounded text-[12px] text-body hover:text-ink hover:bg-[#191F2A] transition-colors cursor-pointer"
          >
            All
          </button>
          <button
            type="button"
            disabled={selectedKeys.size === 0}
            onClick={clearKeySelection}
            className="px-2 py-0.5 rounded text-[12px] text-muted hover:text-ink hover:bg-[#191F2A] disabled:opacity-35 transition-colors cursor-pointer disabled:cursor-default"
          >
            Clear
          </button>
        </div>
      </div>

      {/* Main 2-Column Flat Desktop Layout */}
      <div className="flex flex-col xl:flex-row items-stretch gap-4">
        {/* Left Card (~356px): Sub-tab switcher + Keys Inspector/Presets OR 128-Node Macros */}
        <div className="xl:w-[368px] shrink-0 rounded-xl border border-[#1E2430] bg-[#12161E] p-4 flex flex-col gap-3">
          {/* Desktop-parity Segmented Track inside Left Card */}
          <div className="grid grid-cols-2 gap-1 rounded-lg border border-[#1E2430] bg-[#0E1118] p-1">
            {(
              [
                { id: 'remap', label: 'Keys' },
                { id: 'macros', label: `Macros (${usedNodes}/128)` },
              ] as const
            ).map((tab) => {
              const active = subTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => {
                    setSubTab(tab.id);
                    setRecording(false);
                    setActiveCategory('All');
                  }}
                  className={`h-7 rounded-md text-[12.5px] transition-colors cursor-pointer ${
                    active
                      ? 'bg-accent text-on-accent font-semibold'
                      : 'text-muted hover:text-ink font-medium'
                  }`}
                >
                  {tab.label}
                </button>
              );
            })}
          </div>

          {subTab === 'remap' ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <span className="text-[15px] font-semibold text-ink">Remap keys</span>
                <span className="font-mono text-[11px] text-muted">
                  {LAYER_LABELS[activeLayer]}
                </span>
              </div>
              <p className="text-[12.5px] leading-relaxed text-muted">
                Select keys above and click or drag a binding from the palette on the right.
              </p>

              {/* Selected Key Readout */}
              <div className="flex flex-col gap-2 rounded-lg border border-[#1E2430] bg-[#0E1118] p-3">
                {singleSelectedKey !== null ? (
                  (() => {
                    const idx = singleSelectedKey;
                    const code = curLayerMap[idx] ?? KC_NONE;
                    return (
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[12.5px] font-semibold text-accent truncate">
                          Editing key: {KEYS_61[idx]?.shortLabel ?? `Key ${idx}`} ={' '}
                          {formatKeycode(code)}
                        </span>
                        <span className="shrink-0 rounded border border-[#1E2430] bg-[#12161E] px-1.5 py-0.5 font-mono text-[10.5px] text-muted">
                          0x{code.toString(16).toUpperCase().padStart(2, '0')}
                        </span>
                      </div>
                    );
                  })()
                ) : selectedList.length > 1 ? (
                  <div className="text-[12.5px] font-semibold text-accent">
                    Editing {selectedList.length} keys on {LAYER_LABELS[activeLayer]}
                  </div>
                ) : (
                  <div className="text-[12px] text-muted">
                    Select a key on the keyboard above
                  </div>
                )}

                <div className="grid grid-cols-3 gap-1.5">
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={selectedList.length === 0}
                    onClick={() => assignKeycodeToKeys(selectedList, KC_TRANSPARENT)}
                  >
                    ▽ Trans
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={selectedList.length === 0}
                    onClick={() => assignKeycodeToKeys(selectedList, KC_NONE)}
                  >
                    ⊘ Disable
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={selectedList.length === 0}
                    onClick={() => {
                      mutateDraft((d) => {
                        for (const k of selectedList) {
                          d.keymaps[activeLayer][k] =
                            activeLayer === 0 ? defaultMainKeycode(k) : KC_TRANSPARENT;
                        }
                      }, `Reset ${selectedList.length} key(s) on ${LAYER_LABELS[activeLayer]}`);
                    }}
                  >
                    Reset
                  </Button>
                </div>
              </div>

              {/* Collapsible Layout Presets */}
              <div className="flex flex-col gap-2 pt-1">
                <button
                  type="button"
                  aria-expanded={presetsOpen}
                  onClick={() => setPresetsOpen((o) => !o)}
                  className="flex items-center justify-between gap-2 rounded-lg border border-[#1E2430] bg-[#0E1118] px-3 py-2 text-left transition-colors hover:border-[#2C3445] cursor-pointer"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <CapsLabel>Layout presets</CapsLabel>
                    <span className="text-[11.5px] text-body truncate">
                      {activePresetMeta ? activePresetMeta.label : `${STUDIO_REMAP_PRESETS.length} presets`}
                    </span>
                  </div>
                  <Icon
                    name={presetsOpen ? 'chev-up' : 'chev-down'}
                    size={14}
                    className="text-muted shrink-0"
                  />
                </button>

                {presetsOpen && (
                  <div className="grid grid-cols-3 gap-1.5">
                    {STUDIO_REMAP_PRESETS.map((preset) => {
                      const built = preset.build();
                      const isActive = keymapsEqual(curLayerMap, built);
                      const warnBase = Boolean(preset.warnOnBase && activeLayer === 0);
                      const armed = warnBase && confirmBaseFnPreset;

                      return (
                        <button
                          key={preset.id}
                          type="button"
                          title={preset.description}
                          onClick={() => {
                            if (warnBase && !confirmBaseFnPreset) {
                              setConfirmBaseFnPreset(true);
                              addToast(
                                'warn',
                                'Function preset on Main Layer',
                                'Click Function again to confirm, or switch to Fn Layer 1 first.',
                              );
                              return;
                            }
                            setConfirmBaseFnPreset(false);
                            mutateDraft((d) => {
                              d.keymaps[activeLayer] = preset.build();
                            }, `Apply ${preset.label} preset to ${LAYER_LABELS[activeLayer]}`);
                          }}
                          className={`flex flex-col items-center justify-center gap-1 h-[60px] px-2 rounded-lg border transition-colors cursor-pointer ${
                            armed
                              ? 'bg-warn-bg border-warn-border text-warn'
                              : isActive
                              ? 'bg-accent/15 border-accent text-ink font-semibold'
                              : 'bg-[#0E1118] border-[#1E2430] text-body hover:border-accent hover:text-ink'
                          }`}
                        >
                          <Icon
                            name={preset.icon}
                            size={18}
                            className={
                              armed ? 'text-warn' : isActive ? 'text-accent' : 'text-ink'
                            }
                          />
                          <span className="text-[11px] leading-tight truncate">
                            {armed ? 'Confirm?' : preset.label}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              <p className="mt-auto pt-1 text-[11px] text-muted">
                The protected bootloader key is excluded from remapping for safety.
              </p>
            </>
          ) : (
            /* 128-Node Macros Left Body */
            <>
              <div className="flex items-center justify-between gap-2">
                <span className="text-[15px] font-semibold text-ink">Macros</span>
                <StatusPill
                  tone={budgetWarn ? 'warn' : 'neutral'}
                  dot={false}
                  className="font-mono text-[11px] py-0 px-2"
                >
                  {usedNodes} / {LIBHMK_LIMITS.NUM_MACRO_NODES}
                </StatusPill>
              </div>

              {/* 128-Node Budget Bar */}
              <div className="w-full h-1.5 rounded-full bg-[#0E1118] overflow-hidden border border-[#1E2430]">
                <div
                  className={`h-full rounded-full transition-all ${
                    budgetWarn ? 'bg-warn' : 'bg-accent'
                  }`}
                  style={{ width: `${(budgetFrac * 100).toFixed(1)}%` }}
                />
              </div>

              {/* Bound Macros on Active Layer */}
              {boundMacrosOnLayer.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  <CapsLabel>Bound macros on {LAYER_SHORT[activeLayer]}</CapsLabel>
                  <div className="flex flex-col gap-1 max-h-[118px] overflow-y-auto pr-1">
                    {boundMacrosOnLayer.map((entry) => {
                      const isSelected = singleSelectedKey === entry.keyIndex;
                      const preview =
                        entry.steps.length === 0
                          ? 'Empty'
                          : `${entry.steps
                              .slice(0, 4)
                              .map((s) => formatKeycode(s.keycode, { compact: true }))
                              .join(', ')}${
                              entry.steps.length > 4
                                ? ` +${entry.steps.length - 4}`
                                : ''
                            } (${entry.steps.length})`;
                      return (
                        <div
                          key={entry.slotIndex}
                          className={`flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg border transition-colors ${
                            isSelected
                              ? 'bg-[#191F2A] border-accent'
                              : 'bg-[#0E1118] border-[#1E2430] hover:border-[#2C3445]'
                          }`}
                        >
                          <button
                            type="button"
                            onClick={() => {
                              setSelectedKeys([entry.keyIndex]);
                              setMacroDraft(readMacroChain(draft.macros, entry.head));
                              setLastClearedDraft(null);
                              setRecording(false);
                            }}
                            className="flex flex-col min-w-0 flex-1 text-left cursor-pointer"
                          >
                            <div className="flex items-center gap-2">
                              <span className="text-[12px] font-bold text-accent">
                                {KEYS_61[entry.keyIndex]?.label ?? `Key ${entry.keyIndex}`}
                              </span>
                              <span className="font-mono text-[10px] text-faint">
                                Click to edit
                              </span>
                            </div>
                            <span className="text-[11px] text-body truncate">
                              {preview}
                            </span>
                          </button>
                          <button
                            type="button"
                            title={
                              confirmDeleteMacroSlot === entry.slotIndex
                                ? 'Click again to delete this macro'
                                : 'Delete macro and free nodes'
                            }
                            aria-label={
                              confirmDeleteMacroSlot === entry.slotIndex
                                ? `Confirm delete macro on ${KEYS_61[entry.keyIndex]?.label}`
                                : `Delete macro on ${KEYS_61[entry.keyIndex]?.label}`
                            }
                            onClick={() => {
                              if (confirmDeleteMacroSlot !== entry.slotIndex) {
                                setConfirmDeleteMacroSlot(entry.slotIndex);
                                return;
                              }
                              setConfirmDeleteMacroSlot(null);
                              handleDeleteBoundMacro(entry.slotIndex, entry.keyIndex);
                            }}
                            className={
                              confirmDeleteMacroSlot === entry.slotIndex
                                ? 'h-7 px-2 shrink-0 flex items-center justify-center rounded border border-bad bg-bad text-[11px] font-semibold text-white cursor-pointer'
                                : 'h-7 w-7 shrink-0 flex items-center justify-center rounded text-muted hover:bg-bad-bg hover:text-bad cursor-pointer'
                            }
                          >
                            {confirmDeleteMacroSlot === entry.slotIndex ? (
                              'Delete?'
                            ) : (
                              <Icon name="trash" size={13} />
                            )}
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Live Keyboard Recorder Bar */}
              <div className="flex items-center justify-between gap-2 rounded-lg border border-[#1E2430] bg-[#0E1118] p-2">
                <Button
                  size="sm"
                  variant={recording ? 'danger' : 'primary'}
                  onClick={() => setRecording((r) => !r)}
                >
                  <span
                    className={`h-2 w-2 rounded-full ${
                      recording ? 'bg-white animate-pulse' : 'bg-on-accent'
                    }`}
                  />
                  {recording ? 'Stop' : 'Record macro'}
                </Button>
                <label className="flex items-center gap-1.5 text-[11.5px] text-body cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={recordRealDelays}
                    onChange={(e) => setRecordRealDelays(e.target.checked)}
                    className="accent-[var(--accent)] cursor-pointer"
                  />
                  <span>Real delays</span>
                </label>
                <span className="font-mono text-[11px] text-muted">
                  {macroDraft.length} st
                </span>
              </div>

              {recording && (
                <InfoBox tone="bad" icon="warning" className="py-2 text-[11.5px]">
                  <strong>Recording...</strong> Keystrokes are captured here and paused from typing
                  in other apps. Click <strong>Stop</strong> when done.
                </InfoBox>
              )}

              {/* Step Sequence Header */}
              <div className="flex items-center justify-between gap-2">
                <CapsLabel>Macro steps</CapsLabel>
                <div className="flex items-center gap-1">
                  {lastClearedDraft !== null && macroDraft.length === 0 && (
                    <button
                      type="button"
                      onClick={() => {
                        setMacroDraft(lastClearedDraft);
                        setLastClearedDraft(null);
                      }}
                      className="px-2 py-0.5 rounded border border-accent/50 bg-accent/10 text-[11px] font-semibold text-accent hover:bg-accent/20 cursor-pointer"
                    >
                      Undo clear
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={macroDraft.length === 0}
                    onClick={() =>
                      setMacroDraft((prev) =>
                        prev.length === 0
                          ? prev
                          : [
                              ...prev.slice(0, -1),
                              {
                                ...prev[prev.length - 1],
                                delay: Math.min(
                                  MAX_MACRO_DELAY_MS,
                                  prev[prev.length - 1].delay + 50,
                                ),
                              },
                            ],
                      )
                    }
                    className="px-1.5 py-0.5 rounded text-[11px] text-body hover:text-ink hover:bg-[#191F2A] disabled:opacity-35 cursor-pointer"
                  >
                    +50ms
                  </button>
                  <button
                    type="button"
                    disabled={macroDraft.length === 0}
                    onClick={() => setMacroDraft((prev) => prev.slice(0, -1))}
                    className="px-1.5 py-0.5 rounded text-[11px] text-body hover:text-ink hover:bg-[#191F2A] disabled:opacity-35 cursor-pointer"
                  >
                    Undo
                  </button>
                  <button
                    type="button"
                    disabled={macroDraft.length === 0}
                    onClick={() => {
                      setLastClearedDraft(macroDraft);
                      setMacroDraft([]);
                    }}
                    className="px-1.5 py-0.5 rounded text-[11px] text-muted hover:text-bad hover:bg-bad-bg disabled:opacity-35 cursor-pointer"
                  >
                    Clear
                  </button>
                </div>
              </div>

              {/* Editable Steps List */}
              <div className="flex flex-col gap-1 max-h-[210px] overflow-y-auto pr-1 flex-1">
                {macroDraft.length === 0 ? (
                  <div className="rounded-lg border border-[#1E2430] bg-[#0E1118] p-3 text-[12px] text-muted leading-relaxed">
                    Click <strong>Record macro</strong> or click keys on the right to add steps, or pick a bound macro above.
                  </div>
                ) : (
                  macroDraft.map((step, idx) => {
                    const badge = actionLabel(step.action);
                    return (
                      <div
                        key={idx}
                        className="flex items-center gap-1.5 px-2 py-1 rounded-md border border-[#1E2430] bg-[#0E1118] text-[12px]"
                      >
                        <span className="w-4 font-mono text-[10.5px] text-faint shrink-0">
                          {idx + 1}.
                        </span>
                        <button
                          type="button"
                          title="Click to cycle Press / Tap / Release"
                          onClick={() =>
                            setMacroDraft((prev) =>
                              prev.map((s, i) =>
                                i === idx
                                  ? {
                                      ...s,
                                      action:
                                        s.action === 1 ? 2 : s.action === 2 ? 3 : 1,
                                    }
                                  : s,
                              ),
                            )
                          }
                          className={`w-11 h-5 rounded border font-mono text-[9.5px] font-bold shrink-0 cursor-pointer ${badge.cls}`}
                        >
                          {badge.text}
                        </button>
                        <span className="flex-1 min-w-0 font-medium text-ink truncate">
                          {formatKeycode(step.keycode)}
                        </span>
                        <label className="flex items-center gap-0.5 rounded border border-[#1E2430] bg-[#12161E] px-1 h-6 shrink-0 focus-within:border-accent">
                          <input
                            type="number"
                            min={0}
                            max={MAX_MACRO_DELAY_MS}
                            value={step.delay}
                            aria-label={`Step ${idx + 1} delay in ms`}
                            onChange={(e) => {
                              const v = Math.max(
                                0,
                                Math.min(
                                  MAX_MACRO_DELAY_MS,
                                  Number.parseInt(e.target.value, 10) || 0,
                                ),
                              );
                              setMacroDraft((prev) =>
                                prev.map((s, i) => (i === idx ? { ...s, delay: v } : s)),
                              );
                            }}
                            className="w-10 rounded border border-transparent bg-transparent text-right font-mono text-[11px] text-ink focus:border-accent focus:outline-none focus-visible:ring-1 focus-visible:ring-accent [appearance:textfield]"
                          />
                          <span className="font-mono text-[9.5px] text-muted">ms</span>
                        </label>
                        <div className="flex items-center gap-0.5 shrink-0">
                          <button
                            type="button"
                            disabled={idx === 0}
                            aria-label="Move step up"
                            onClick={() =>
                              setMacroDraft((prev) => {
                                if (idx === 0) return prev;
                                const next = [...prev];
                                [next[idx - 1], next[idx]] = [next[idx], next[idx - 1]];
                                return next;
                              })
                            }
                            className="h-7 w-7 flex items-center justify-center rounded text-muted hover:text-ink hover:bg-[#191F2A] disabled:opacity-25 cursor-pointer disabled:cursor-default"
                          >
                            <Icon name="chev-up" size={12} />
                          </button>
                          <button
                            type="button"
                            disabled={idx === macroDraft.length - 1}
                            aria-label="Move step down"
                            onClick={() =>
                              setMacroDraft((prev) => {
                                if (idx >= prev.length - 1) return prev;
                                const next = [...prev];
                                [next[idx + 1], next[idx]] = [next[idx], next[idx + 1]];
                                return next;
                              })
                            }
                            className="h-7 w-7 flex items-center justify-center rounded text-muted hover:text-ink hover:bg-[#191F2A] disabled:opacity-25 cursor-pointer disabled:cursor-default"
                          >
                            <Icon name="chev-down" size={12} />
                          </button>
                        </div>
                        <button
                          type="button"
                          aria-label="Delete step"
                          onClick={() =>
                            setMacroDraft((prev) => prev.filter((_, i) => i !== idx))
                          }
                          className="ml-1.5 h-7 w-7 flex items-center justify-center rounded text-muted hover:bg-bad-bg hover:text-bad cursor-pointer"
                        >
                          <Icon name="close" size={12} />
                        </button>
                      </div>
                    );
                  })
                )}
              </div>

              <Button
                variant="primary"
                className="w-full"
                disabled={macroDraft.length === 0 || singleSelectedKey === null}
                onClick={handleBindMacroDraft}
              >
                {singleSelectedKey !== null
                  ? `Bind to ${KEYS_61[singleSelectedKey]?.label ?? `Key ${singleSelectedKey}`}`
                  : 'Select 1 key above'}
              </Button>
            </>
          )}
        </div>

        {/* Right Card (flex-1): Searchable Categorized Keycode Palette */}
        <div className="flex-1 min-w-0 rounded-xl border border-[#1E2430] bg-[#12161E] p-4 flex flex-col gap-3">
          {subTab === 'macros' && (
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[15px] font-semibold text-ink">Add steps</span>
              <div className="flex flex-wrap items-center gap-2">
                <div className="flex gap-0.5 rounded-md border border-[#1E2430] bg-[#0E1118] p-0.5">
                  {(
                    [
                      { mode: MACRO_ACTION_TAP, label: 'Tap' },
                      { mode: MACRO_ACTION_PRESS, label: 'Down' },
                      { mode: MACRO_ACTION_RELEASE, label: 'Up' },
                    ] as const
                  ).map((m) => (
                    <button
                      key={m.mode}
                      type="button"
                      onClick={() => setMacroAddMode(m.mode)}
                      className={`px-2.5 py-0.5 rounded text-[11.5px] font-semibold transition-colors cursor-pointer ${
                        macroAddMode === m.mode
                          ? 'bg-accent text-on-accent'
                          : 'text-muted hover:text-ink'
                      }`}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>

                <div className="flex gap-0.5 rounded-md border border-[#1E2430] bg-[#0E1118] p-0.5">
                  {[10, 20, 50, 100].map((ms) => (
                    <button
                      key={ms}
                      type="button"
                      onClick={() => setMacroDefaultDelay(ms)}
                      className={`px-2 py-0.5 rounded font-mono text-[11px] font-semibold transition-colors cursor-pointer ${
                        macroDefaultDelay === ms
                          ? 'bg-accent text-on-accent'
                          : 'text-muted hover:text-ink'
                      }`}
                    >
                      {ms} ms
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          {/* Search Bar */}
          <div className="flex items-center gap-2">
            <div className="relative flex-1">
              <Icon
                name="search"
                size={15}
                className="absolute left-3 top-1/2 -translate-y-1/2 text-muted pointer-events-none"
              />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder={
                  subTab === 'remap'
                    ? 'Search bindings or drag onto any key...'
                    : 'Filter keys for macros (letters, modifiers, navigation, F-keys, media, mouse)...'
                }
                aria-label="Search keycodes"
                className="h-9 w-full rounded-lg border border-[#1E2430] bg-[#0E1118] pl-9 pr-8 text-[13px] text-ink placeholder:text-muted focus:border-accent focus:outline-none"
              />
              {searchQuery && (
                <button
                  type="button"
                  aria-label="Clear search"
                  onClick={() => setSearchQuery('')}
                  className="absolute right-2 top-1/2 -translate-y-1/2 h-5 w-5 flex items-center justify-center rounded text-muted hover:text-ink cursor-pointer"
                >
                  <Icon name="close" size={12} />
                </button>
              )}
            </div>
            <span className="font-mono text-[11px] text-muted shrink-0">
              {paletteEntries.length} keys
            </span>
          </div>

          {/* Category Filter Pills */}
          <div className="flex flex-wrap gap-1.5">
            {visibleCategories.map((cat) => {
              const active = activeCategory === cat;
              return (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setActiveCategory(cat)}
                  className={`flex items-center gap-1.5 h-7 px-2.5 rounded-md border text-[11.5px] font-medium transition-colors cursor-pointer ${
                    active
                      ? 'bg-accent text-on-accent border-accent font-semibold'
                      : 'bg-[#0E1118] text-body border-[#1E2430] hover:border-[#2C3445] hover:text-ink'
                  }`}
                >
                  {cat !== 'All' && (
                    <Icon
                      name={categoryIcon(cat)}
                      size={12}
                      className={active ? 'text-on-accent' : 'text-muted'}
                    />
                  )}
                  <span>{cat}</span>
                </button>
              );
            })}
          </div>

          {subTab === 'remap' && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#1E2430] bg-[#0E1118] px-3 py-1.5">
              {selectedKeys.size === 0 ? (
                <span className="text-[12px] text-muted">
                  Select a key on the keyboard above
                </span>
              ) : singleSelectedKey !== null ? (
                <StatusPill tone="accent" dot={false}>
                  Editing key: {KEYS_61[singleSelectedKey]?.shortLabel ?? `Key ${singleSelectedKey}`}
                </StatusPill>
              ) : (
                <StatusPill tone="accent" dot={false}>
                  Editing {selectedKeys.size} keys
                </StatusPill>
              )}
              <span className="text-[11px] text-muted">
                {selectedKeys.size === 0
                  ? 'Select a key above to enable assignment'
                  : 'Click a tile or drag onto any key'}
              </span>
            </div>
          )}

          {/* Keycode Grid */}
          <div className="max-h-[380px] overflow-y-auto pr-1">
            {paletteEntries.length === 0 ? (
              <div className="py-10 text-center text-[13px] text-muted">
                No keys matching &quot;{searchQuery.trim()}&quot;
              </div>
            ) : (
              <div className="grid grid-cols-4 sm:grid-cols-6 md:grid-cols-8 gap-1.5">
                {paletteEntries.map((item) => (
                  <KeycodeTile
                    key={item.code}
                    item={item}
                    draggable={subTab === 'remap'}
                    disabled={
                      subTab === 'remap'
                        ? selectedKeys.size === 0
                        : macroDraft.length >= LIBHMK_LIMITS.NUM_MACRO_NODES
                    }
                    onClick={() => {
                      if (subTab === 'macros') {
                        setLastClearedDraft(null);
                        setMacroDraft((prev) =>
                          prev.length >= LIBHMK_LIMITS.NUM_MACRO_NODES
                            ? prev
                            : [
                                ...prev,
                                {
                                  keycode: item.code,
                                  action: macroAddMode,
                                  delay: macroDefaultDelay,
                                },
                              ],
                        );
                        return;
                      }
                      if (selectedList.length === 0) return;
                      assignKeycodeToKeys(selectedList, item.code);
                    }}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

export default RemapMacrosView;
