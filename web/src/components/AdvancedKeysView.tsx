import { useEffect, useMemo, useState } from 'react';
import {
  LIBHMK_LIMITS,
  displayMmFor,
  freeMacroChain,
  mmToDistFor,
  type LibhmkAdvancedKey,
  type LibhmkAdvancedKeyData,
} from '@/hid';
import { HELP_POPOVERS } from '@/data/helpContent';
import { formatKeycode } from '@/data/keycodes';
import { KEYS_61, KEY_COUNT, keyByIndex } from '@/layout/keys61';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from '@/components/Keyboard61';
import { Icon, type IconName } from '@/components/Icon';
import { Button, CapsLabel, Card, CardTitle, HelpDot, InfoBox, StatusPill } from '@/components/ui';
import { SocdDiagram } from '@/components/advanced/SocdDiagram';
import { DksMatrixEditor } from '@/components/advanced/DksMatrixEditor';
import { KeycodePickerInline } from '@/components/advanced/KeycodePickerInline';

type AdvModeKind = 'rs' | 'socd' | 'dks' | 'mt' | 'tgl';

interface AdvEditorState {
  kind: AdvModeKind;
  /** `null` when creating a new slot, or `0..31` when editing an existing slot. */
  editSlot: number | null;
  layer: number;
  key1: number | null;
  key2: number | null;
  pickingPairSlot: 0 | 1;
  pickingTrigger: boolean;
  socdBehavior: number;
  dksKeycodes: [number, number, number, number];
  dksBitmap: [number, number, number, number];
  dksBottomOutMm: number;
  dksPickingRow: number | null;
  mtTapCode: number;
  mtHoldCode: number;
  mtTermMs: number;
  mtHoldOnOther: boolean;
  mtPickingAction: 'tap' | 'hold' | null;
  tglCode: number;
  tglTermMs: number;
  tglPickingAction: boolean;
}

const LAYER_NAMES = ['Main (L0)', 'Fn 1', 'Fn 2', 'Fn 3'] as const;

const MODE_CARDS: readonly {
  kind: AdvModeKind;
  badge: string;
  icon: IconName;
  title: string;
  description: string;
}[] = [
  {
    kind: 'rs',
    badge: 'RS',
    icon: 'ak-rs',
    title: 'Rappy Snappy (Rapid Stop)',
    description:
      'Compares 2 opposing keys in real time and activates whichever key is pressed deeper.',
  },
  {
    kind: 'socd',
    badge: 'SOCD',
    icon: 'ak-socd',
    title: 'Snappy Tappy (SOCD / Null Bind)',
    description:
      'Resolves simultaneous opposing keys such as A and D using Last Input, Priority, or Neutral.',
  },
  {
    kind: 'dks',
    badge: 'DKS',
    icon: 'ak-dks',
    title: 'Dynamic Keystroke (DKS)',
    description:
      'Binds up to 4 actions across shallow press, bottom-out, shallow release, and top release.',
  },
  {
    kind: 'mt',
    badge: 'MT',
    icon: 'ak-mt',
    title: 'Mod-Tap (MT)',
    description:
      'Sends one key on a quick tap and a second key when held.',
  },
  {
    kind: 'tgl',
    badge: 'TGL',
    icon: 'ak-tgl',
    title: 'Toggle Key (TGL)',
    description:
      'Holds an action down on tap and releases it on the next tap. Holding works normally.',
  },
];

const SOCD_MODES: readonly { behavior: number; label: string }[] = [
  { behavior: 0, label: 'Last Input' },
  { behavior: 1, label: 'Key 1 Wins' },
  { behavior: 2, label: 'Key 2 Wins' },
  { behavior: 3, label: 'Neutral' },
];

const MT_TERM_PRESETS = [100, 150, 200, 250, 300] as const;

function defaultEditorFor(kind: AdvModeKind, layer: number, initialKey: number | null): AdvEditorState {
  return {
    kind,
    editSlot: null,
    layer,
    key1: kind === 'rs' || kind === 'socd' ? 29 : initialKey,
    key2: kind === 'rs' || kind === 'socd' ? 31 : null,
    pickingPairSlot: 0,
    pickingTrigger: initialKey === null,
    socdBehavior: 0,
    dksKeycodes: [0x18, 0x7c, 0, 0],
    dksBitmap: [0b10_00_00_01, 0b10_10_01_00, 0, 0],
    dksBottomOutMm: 3.2,
    dksPickingRow: null,
    mtTapCode: 0x27,
    mtHoldCode: 0x7b,
    mtTermMs: 200,
    mtHoldOnOther: true,
    mtPickingAction: null,
    tglCode: 0x7c,
    tglTermMs: 200,
    tglPickingAction: false,
  };
}

function keyLabelOf(idx: number | null): string {
  if (idx === null) return 'Click a key above';
  return keyByIndex(idx)?.shortLabel ?? `Key #${idx}`;
}

function slotBadge(data: LibhmkAdvancedKeyData): { code: string; icon: IconName; title: string } {
  switch (data.kind) {
    case 'null_bind':
      return data.behavior === 4
        ? { code: 'RS', icon: 'ak-rs', title: 'Rappy Snappy' }
        : { code: 'SOCD', icon: 'ak-socd', title: 'SOCD / Null Bind' };
    case 'dks':
      return { code: 'DKS', icon: 'ak-dks', title: 'Dynamic Keystroke' };
    case 'tap_hold':
      return { code: 'MT', icon: 'ak-mt', title: 'Mod-Tap' };
    case 'toggle':
      return { code: 'TGL', icon: 'ak-tgl', title: 'Toggle Key' };
    case 'macro':
      return { code: 'MAC', icon: 'advanced', title: 'On-Key Macro' };
    default:
      return { code: '', icon: 'advanced', title: 'Empty' };
  }
}

function slotDescription(ak: LibhmkAdvancedKey, travelMm: number): string {
  const layerTag = LAYER_NAMES[ak.layer] ?? `L${ak.layer}`;
  const k1 = keyLabelOf(ak.key);
  switch (ak.data.kind) {
    case 'null_bind': {
      const k2 = keyLabelOf(ak.data.secondaryKey);
      const modeName =
        ak.data.behavior === 4
          ? 'Depth Priority'
          : ak.data.behavior === 1
          ? 'Key 1 Wins'
          : ak.data.behavior === 2
          ? 'Key 2 Wins'
          : ak.data.behavior === 3
          ? 'Neutral'
          : 'Last Input';
      return `${k1} + ${k2} · ${modeName} · ${layerTag}`;
    }
    case 'dks': {
      const bound = ak.data.keycodes.filter((c) => c !== 0).map((c) => formatKeycode(c));
      const mm = displayMmFor(ak.data.bottomOutPoint, travelMm).toFixed(2);
      return `${k1}: ${bound.length > 0 ? bound.join(' / ') : 'No bindings'} (${mm} mm) · ${layerTag}`;
    }
    case 'tap_hold':
      return `${k1}: Tap ${formatKeycode(ak.data.tapKeycode)} / Hold ${formatKeycode(
        ak.data.holdKeycode,
      )} (${ak.data.tappingTerm} ms) · ${layerTag}`;
    case 'toggle':
      return `${k1}: Hold ${formatKeycode(ak.data.keycode)} (${ak.data.tappingTerm} ms) · ${layerTag}`;
    case 'macro':
      return `${k1}: Macro #${ak.data.head} · ${layerTag}`;
    default:
      return '';
  }
}

function sameAdvancedKey(a: LibhmkAdvancedKey | undefined, b: LibhmkAdvancedKey | undefined): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function AdvancedKeysView() {
  const {
    draft,
    liveStatus,
    dirtyKeys,
    boardFinish,
    accentHex,
    localPrefs,
    getTravelMm,
    mutateDraft,
    source,
    demoKeyPressStart,
    demoKeyPressEnd,
    setActiveTab,
    addToast,
    savingDraft,
  } = useStudio();
  const { depthsMm } = useTelemetry();

  const [activeLayer, setActiveLayer] = useState<number>(0);
  const [editor, setEditor] = useState<AdvEditorState | null>(null);
  const [confirmDeleteSlot, setConfirmDeleteSlot] = useState<number | null>(null);

  useEffect(() => {
    if (confirmDeleteSlot === null) return;
    const id = window.setTimeout(() => setConfirmDeleteSlot(null), 3500);
    return () => window.clearTimeout(id);
  }, [confirmDeleteSlot]);

  const slots = draft?.advancedKeys ?? [];
  const activeSlots = useMemo(
    () =>
      slots
        .map((ak, slotIdx) => ({ slotIdx, ak }))
        .filter((item) => item.ak.data.kind !== 'none'),
    [slots],
  );

  const usedCount = activeSlots.length;
  const maxSlots = LIBHMK_LIMITS.NUM_ADVANCED_KEYS;
  const isFull = usedCount >= maxSlots;

  // Build per-key visual metadata for Keyboard61 in mode="advanced"
  const { keyMeta, highlightedSelection } = useMemo(() => {
    const meta: (KeyVisualMeta | undefined)[] = new Array(KEY_COUNT).fill(undefined);
    const viewLayer = editor ? editor.layer : activeLayer;

    for (const { ak } of activeSlots) {
      if (ak.layer !== viewLayer) continue;
      const badge = slotBadge(ak.data).code;
      if (ak.key >= 0 && ak.key < KEY_COUNT) {
        meta[ak.key] = {
          ...meta[ak.key],
          advBadge: badge,
          highlighted: true,
        };
      }
      if (ak.data.kind === 'null_bind') {
        const k2 = ak.data.secondaryKey;
        if (k2 >= 0 && k2 < KEY_COUNT) {
          meta[k2] = {
            ...meta[k2],
            advBadge: badge,
            highlighted: true,
          };
        }
      }
    }

    const sel = new Set<number>();
    if (editor) {
      if (editor.key1 !== null) {
        sel.add(editor.key1);
        meta[editor.key1] = {
          ...meta[editor.key1],
          cornerLabel: editor.kind === 'rs' || editor.kind === 'socd' ? 'K1' : 'TRIG',
          highlighted: true,
        };
      }
      if ((editor.kind === 'rs' || editor.kind === 'socd') && editor.key2 !== null) {
        sel.add(editor.key2);
        meta[editor.key2] = {
          ...meta[editor.key2],
          cornerLabel: 'K2',
          highlighted: true,
        };
      }
    }

    return { keyMeta: meta, highlightedSelection: sel };
  }, [activeLayer, activeSlots, editor]);

  const handleKeyboardClick = (keyIdx: number) => {
    if (!editor) {
      const hit = activeSlots.find(
        ({ ak }) =>
          ak.layer === activeLayer &&
          ak.data.kind !== 'macro' &&
          (ak.key === keyIdx ||
            (ak.data.kind === 'null_bind' && ak.data.secondaryKey === keyIdx)),
      );
      if (hit) {
        openSlotForEdit(hit.slotIdx, hit.ak);
      }
      return;
    }

    if (editor.kind === 'rs' || editor.kind === 'socd') {
      setEditor((prev) => {
        if (!prev) return prev;
        if (prev.pickingPairSlot === 0) {
          return {
            ...prev,
            key1: keyIdx,
            key2: prev.key2 === keyIdx ? null : prev.key2,
            pickingPairSlot: 1,
          };
        }
        return {
          ...prev,
          key2: keyIdx,
          key1: prev.key1 === keyIdx ? null : prev.key1,
          pickingPairSlot: 0,
        };
      });
    } else {
      setEditor((prev) =>
        prev
          ? {
              ...prev,
              key1: keyIdx,
              pickingTrigger: false,
            }
          : prev,
      );
    }
  };

  const openSlotForEdit = (slotIdx: number, ak: LibhmkAdvancedKey) => {
    setActiveLayer(ak.layer);
    const travel = getTravelMm(ak.key);
    if (ak.data.kind === 'null_bind') {
      const isRs = ak.data.behavior === 4;
      setEditor({
        ...defaultEditorFor(isRs ? 'rs' : 'socd', ak.layer, ak.key),
        editSlot: slotIdx,
        key1: ak.key,
        key2: ak.data.secondaryKey,
        socdBehavior: isRs ? 0 : ak.data.behavior,
        pickingPairSlot: 0,
      });
    } else if (ak.data.kind === 'dks') {
      setEditor({
        ...defaultEditorFor('dks', ak.layer, ak.key),
        editSlot: slotIdx,
        key1: ak.key,
        pickingTrigger: false,
        dksKeycodes: [...ak.data.keycodes] as [number, number, number, number],
        dksBitmap: [...ak.data.bitmap] as [number, number, number, number],
        dksBottomOutMm: displayMmFor(ak.data.bottomOutPoint, travel),
      });
    } else if (ak.data.kind === 'tap_hold') {
      setEditor({
        ...defaultEditorFor('mt', ak.layer, ak.key),
        editSlot: slotIdx,
        key1: ak.key,
        pickingTrigger: false,
        mtTapCode: ak.data.tapKeycode,
        mtHoldCode: ak.data.holdKeycode,
        mtTermMs: ak.data.tappingTerm,
        mtHoldOnOther: ak.data.holdOnOtherKeyPress,
      });
    } else if (ak.data.kind === 'toggle') {
      setEditor({
        ...defaultEditorFor('tgl', ak.layer, ak.key),
        editSlot: slotIdx,
        key1: ak.key,
        pickingTrigger: false,
        tglCode: ak.data.keycode,
        tglTermMs: ak.data.tappingTerm,
      });
    } else if (ak.data.kind === 'macro') {
      addToast(
        'warn',
        'Macro slot edited in Remap & macros',
        `Slot #${slotIdx + 1} is an on-key macro binding. Opening Remap & macros...`,
      );
      setActiveTab('remap');
    }
  };

  const deleteSlot = (slotIdx: number) => {
    if (!draft || savingDraft) return;
    const removed = draft.advancedKeys[slotIdx];
    const badge = removed ? slotBadge(removed.data).title : `Slot #${slotIdx + 1}`;
    mutateDraft(
      (d) => {
        const cur = d.advancedKeys[slotIdx];
        if (cur?.data.kind === 'macro') {
          freeMacroChain(d.macros, cur.data.head);
        }
        d.advancedKeys[slotIdx] = { layer: 0, key: 0, data: { kind: 'none' } };
      },
      `Removed ${badge} (slot #${slotIdx + 1})`,
    );
    if (editor?.editSlot === slotIdx) {
      setEditor(null);
    }
  };

  const canSaveEditor = useMemo(() => {
    if (!editor || !draft || savingDraft) return false;
    if (editor.editSlot === null && isFull) return false;
    if (editor.kind === 'rs' || editor.kind === 'socd') {
      return editor.key1 !== null && editor.key2 !== null && editor.key1 !== editor.key2;
    }
    if (editor.key1 === null) return false;
    if (editor.kind === 'dks') {
      return editor.dksKeycodes.some((c, i) => c !== 0 && editor.dksBitmap[i] !== 0);
    }
    if (editor.kind === 'mt') {
      return editor.mtTapCode !== 0 && editor.mtHoldCode !== 0;
    }
    return editor.tglCode !== 0;
  }, [draft, editor, isFull, savingDraft]);

  const commitEditor = () => {
    if (!editor || !draft || !canSaveEditor || editor.key1 === null) return;

    let targetSlot = editor.editSlot;
    if (targetSlot === null) {
      const freeIdx = draft.advancedKeys.findIndex((s) => s.data.kind === 'none');
      if (freeIdx === -1) {
        addToast('bad', 'All 32 slots are in use', 'Delete an existing binding to add a new one.');
        return;
      }
      targetSlot = freeIdx;
    }

    const triggerKey = editor.key1;
    const travel = getTravelMm(triggerKey);
    let nextAk: LibhmkAdvancedKey;
    let label: string;

    if (editor.kind === 'rs') {
      const k2 = editor.key2!;
      nextAk = {
        layer: editor.layer,
        key: triggerKey,
        data: { kind: 'null_bind', secondaryKey: k2, behavior: 4, bottomOutPoint: 0 },
      };
      label = `Rappy Snappy: ${keyLabelOf(triggerKey)} + ${keyLabelOf(k2)}`;
    } else if (editor.kind === 'socd') {
      const k2 = editor.key2!;
      nextAk = {
        layer: editor.layer,
        key: triggerKey,
        data: {
          kind: 'null_bind',
          secondaryKey: k2,
          behavior: editor.socdBehavior,
          bottomOutPoint: 0,
        },
      };
      label = `SOCD: ${keyLabelOf(triggerKey)} + ${keyLabelOf(k2)}`;
    } else if (editor.kind === 'dks') {
      nextAk = {
        layer: editor.layer,
        key: triggerKey,
        data: {
          kind: 'dks',
          keycodes: [...editor.dksKeycodes] as [number, number, number, number],
          bitmap: [...editor.dksBitmap] as [number, number, number, number],
          bottomOutPoint: mmToDistFor(editor.dksBottomOutMm, travel),
        },
      };
      label = `DKS on ${keyLabelOf(triggerKey)}`;
    } else if (editor.kind === 'mt') {
      nextAk = {
        layer: editor.layer,
        key: triggerKey,
        data: {
          kind: 'tap_hold',
          tapKeycode: editor.mtTapCode,
          holdKeycode: editor.mtHoldCode,
          tappingTerm: Math.max(50, Math.min(1000, Math.round(editor.mtTermMs))),
          holdOnOtherKeyPress: editor.mtHoldOnOther,
        },
      };
      label = `Mod-Tap on ${keyLabelOf(triggerKey)}`;
    } else {
      nextAk = {
        layer: editor.layer,
        key: triggerKey,
        data: {
          kind: 'toggle',
          keycode: editor.tglCode,
          tappingTerm: Math.max(50, Math.min(1000, Math.round(editor.tglTermMs))),
        },
      };
      label = `Toggle Key on ${keyLabelOf(triggerKey)}`;
    }

    const slotToWrite = targetSlot;
    mutateDraft((d) => {
      d.advancedKeys[slotToWrite] = nextAk;
    }, label);

    addToast('ok', 'Staged in draft', `${label} saved to slot #${slotToWrite + 1}.`);
    setEditor(null);
  };

  if (!draft) {
    return (
      <Card>
        <CardTitle icon="advanced">Advanced keys</CardTitle>
        <p className="mt-2 text-[13px] text-muted">
          Connect MAD60 HE V2 running LeiifaMLv2 or enter Demo mode to configure Rappy Snappy,
          SOCD, Dynamic Keystroke, Mod-Tap, and Toggle Key.
        </p>
      </Card>
    );
  }

  const slotPct = Math.min(100, (usedCount / maxSlots) * 100);
  const advHelpText = HELP_POPOVERS.advanced.paragraphs.join(' ');

  return (
    <div className="flex flex-col gap-4">
      {/* Unboxed Floating Keyboard Centerpiece directly on #0D0F13 */}
      <div className="mx-auto w-full max-w-[880px] pt-1">
        <Keyboard61
          mode="advanced"
          finish={boardFinish}
          accentHex={accentHex}
          depthsMm={depthsMm}
          perKeyTravelMm={localPrefs.switchTravelMm}
          keyMeta={keyMeta}
          selectedKeys={highlightedSelection}
          dirtyKeys={dirtyKeys}
          onKeyClick={(idx) => handleKeyboardClick(idx)}
          onKeyPressStart={source === 'demo' ? demoKeyPressStart : undefined}
          onKeyPressEnd={source === 'demo' ? demoKeyPressEnd : undefined}
        />
      </div>

      {/* Exact Desktop Single-Line Section Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#1E2430] bg-[#12161E] px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-2.5 min-w-0">
          <div className="flex items-center gap-2">
            <span className="text-[14px] font-semibold tracking-[-0.01em] text-ink">
              Advanced keys
            </span>
            <HelpDot title={advHelpText} />
          </div>
          <span className="h-4 w-px bg-[#1E2430]" aria-hidden="true" />
          <span className="text-[12.5px] text-muted truncate">
            {editor
              ? editor.kind === 'rs' || editor.kind === 'socd'
                ? `Click a keycap above to assign ${editor.pickingPairSlot === 0 ? 'Key 1' : 'Key 2'}`
                : 'Click a keycap above to assign the Trigger Key'
              : 'Select keys above to bind or edit active slots'}
          </span>
        </div>

        {/* Inline Layer Selector */}
        <div className="flex items-center gap-1">
          {LAYER_NAMES.map((name, idx) => {
            const curLayer = editor ? editor.layer : activeLayer;
            const on = curLayer === idx;
            return (
              <button
                key={name}
                type="button"
                onClick={() => {
                  setActiveLayer(idx);
                  if (editor) setEditor({ ...editor, layer: idx });
                }}
                className={`rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors cursor-pointer ${
                  on
                    ? 'bg-[#1D2330] text-ink font-semibold border border-[#2B3345]'
                    : 'text-muted hover:text-ink border border-transparent'
                }`}
              >
                {name}
              </button>
            );
          })}
        </div>
      </div>

      {/* Main Split: Left Mode Picker/Editor + Right 32-Slot Manager */}
      <div className="grid grid-cols-1 items-start gap-4 xl:grid-cols-[minmax(0,1fr)_376px]">
        {/* LEFT CARD */}
        {!editor ? (
          <Card className="flex flex-col gap-3">
            <CardTitle subtitle="Select an advanced key type below, or click any active binding on the right to edit it.">
              Add advanced key
            </CardTitle>

            {draft.perfConfig?.tournamentSafe && (
              <InfoBox tone="warn" icon="warning" title="Tournament Safe Mode is ON">
                SOCD Null-Bind, Macros &amp; multi-action DKS are bypassed in hardware for CS2 /
                Vanguard / FACEIT 1:1 compliance. Disable Tournament Safe Mode in Quick Settings or
                Actuation to re-enable them.
              </InfoBox>
            )}

            {isFull && (
              <InfoBox tone="warn" icon="warning" title="All 32 slots are in use">
                Delete an existing binding on the right before adding a new advanced key.
              </InfoBox>
            )}

            <div className="flex flex-col gap-2 pt-1">
              {MODE_CARDS.map((m) => (
                <button
                  key={m.kind}
                  type="button"
                  disabled={isFull || savingDraft}
                  onClick={() => setEditor(defaultEditorFor(m.kind, activeLayer, null))}
                  className="group flex w-full items-center gap-3.5 rounded-lg border border-[#1E2430] bg-[#0E1116] px-3.5 py-3 text-left transition-colors hover:border-accent hover:bg-[#191E28] disabled:opacity-45 disabled:cursor-not-allowed cursor-pointer"
                >
                  <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md border border-[#272E3D] bg-[#191E28]">
                    <Icon name={m.icon} size={20} className="text-accent" />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="text-[13.5px] font-semibold text-ink">{m.title}</span>
                      <span className="font-mono text-[10.5px] font-bold text-accent">
                        {m.badge}
                      </span>
                    </div>
                    <p className="mt-0.5 text-[12px] leading-relaxed text-muted">{m.description}</p>
                  </div>
                  <Icon name="chev-down" size={14} className="-rotate-90 text-muted group-hover:text-accent shrink-0" />
                </button>
              ))}
            </div>
          </Card>
        ) : (
          <Card className="flex flex-col gap-4">
            {/* Editor Header */}
            <div className="flex items-center justify-between gap-3 border-b border-[#1E2430] pb-3">
              <div className="flex items-center gap-2.5 min-w-0">
                <button
                  type="button"
                  onClick={() => setEditor(null)}
                  aria-label="Back to mode list"
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[#272E3D] bg-[#191E28] text-ink hover:bg-[#212836] cursor-pointer"
                >
                  <Icon name="arrow-back" size={15} />
                </button>
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <h3 className="truncate text-[14.5px] font-semibold text-ink">
                      {MODE_CARDS.find((m) => m.kind === editor.kind)?.title}
                    </h3>
                    {editor.editSlot !== null && (
                      <StatusPill tone="accent" dot={false} className="font-mono">
                        Slot #{editor.editSlot + 1}
                      </StatusPill>
                    )}
                  </div>
                  <p className="text-[11.5px] text-muted">
                    Target layer: {LAYER_NAMES[editor.layer]}
                  </p>
                </div>
              </div>
              <StatusPill tone="neutral" dot={false} className="font-mono">
                {MODE_CARDS.find((m) => m.kind === editor.kind)?.badge}
              </StatusPill>
            </div>

            {/* RS & SOCD Pair Editor */}
            {(editor.kind === 'rs' || editor.kind === 'socd') && (
              <div className="flex flex-col gap-3.5">
                <p className="text-[12.5px] text-body">
                  Select <strong>Key 1</strong> or <strong>Key 2</strong> below, then click the
                  physical keycap on the keyboard above.
                </p>

                <div className="flex items-stretch gap-2">
                  <button
                    type="button"
                    onClick={() => setEditor({ ...editor, pickingPairSlot: 0 })}
                    className={`flex flex-1 flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                      editor.pickingPairSlot === 0
                        ? 'border-accent bg-[#191E28]'
                        : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                    }`}
                  >
                    <CapsLabel>Key 1 (primary)</CapsLabel>
                    <span
                      className={`text-[14px] font-bold ${
                        editor.key1 !== null ? 'text-accent' : 'text-muted'
                      }`}
                    >
                      {keyLabelOf(editor.key1)}
                    </span>
                  </button>

                  <Button
                    variant="secondary"
                    size="sm"
                    title="Swap Key 1 and Key 2"
                    disabled={editor.key1 === null && editor.key2 === null}
                    onClick={() =>
                      setEditor({ ...editor, key1: editor.key2, key2: editor.key1 })
                    }
                    className="self-center px-2.5"
                  >
                    Swap
                  </Button>

                  <button
                    type="button"
                    onClick={() => setEditor({ ...editor, pickingPairSlot: 1 })}
                    className={`flex flex-1 flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                      editor.pickingPairSlot === 1
                        ? 'border-accent bg-[#191E28]'
                        : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                    }`}
                  >
                    <CapsLabel>Key 2 (opposing)</CapsLabel>
                    <span
                      className={`text-[14px] font-bold ${
                        editor.key2 !== null ? 'text-accent' : 'text-muted'
                      }`}
                    >
                      {keyLabelOf(editor.key2)}
                    </span>
                  </button>
                </div>

                {/* Quick popular pair presets */}
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="text-[11px] text-muted">Quick pairs:</span>
                  {[
                    { label: 'A + D', k1: 29, k2: 31 },
                    { label: 'W + S', k1: 16, k2: 30 },
                    { label: 'Q + E', k1: 15, k2: 17 },
                  ].map((pair) => (
                    <button
                      key={pair.label}
                      type="button"
                      onClick={() => setEditor({ ...editor, key1: pair.k1, key2: pair.k2 })}
                      className="rounded border border-[#1E2430] bg-[#0E1116] px-2 py-0.5 font-mono text-[11px] text-body hover:border-accent hover:text-ink cursor-pointer"
                    >
                      {pair.label}
                    </button>
                  ))}
                </div>

                {editor.kind === 'socd' && (
                  <div className="flex flex-col gap-1.5">
                    <CapsLabel>Resolution priority mode</CapsLabel>
                    <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
                      {SOCD_MODES.map((m) => {
                        const on = editor.socdBehavior === m.behavior;
                        return (
                          <button
                            key={m.behavior}
                            type="button"
                            onClick={() => setEditor({ ...editor, socdBehavior: m.behavior })}
                            className={`h-8 rounded-lg border text-[12px] font-medium transition-colors cursor-pointer ${
                              on
                                ? 'border-accent bg-accent text-on-accent font-semibold'
                                : 'border-[#1E2430] bg-[#0E1116] text-body hover:border-accent/60 hover:text-ink'
                            }`}
                          >
                            {m.label}
                          </button>
                        );
                      })}
                    </div>
                    {editor.socdBehavior !== 3 && (
                      <p className="text-[11.5px] leading-snug text-muted">
                        Note: Valve CS2 &amp; FACEIT disallow automated SOCD counter-strafing. Turn
                        on <strong className="text-ink">Tournament Safe Mode</strong> in Quick
                        Settings for 1-click 1:1 compliance without deleting your binds.
                      </p>
                    )}
                  </div>
                )}

                <SocdDiagram
                  key1={editor.key1}
                  key2={editor.key2}
                  behavior={editor.kind === 'rs' ? 4 : editor.socdBehavior}
                  depth1Mm={editor.key1 !== null ? depthsMm[editor.key1] ?? 0 : 0}
                  depth2Mm={editor.key2 !== null ? depthsMm[editor.key2] ?? 0 : 0}
                  maxTravelMm={editor.key1 !== null ? getTravelMm(editor.key1) : 3.5}
                />
              </div>
            )}

            {/* DKS Editor */}
            {editor.kind === 'dks' && (
              <div className="flex flex-col gap-3.5">
                <button
                  type="button"
                  onClick={() =>
                    setEditor({ ...editor, pickingTrigger: true, dksPickingRow: null })
                  }
                  className={`flex flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                    editor.pickingTrigger
                      ? 'border-accent bg-[#191E28]'
                      : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                  }`}
                >
                  <CapsLabel>Trigger Key (click keyboard above to assign)</CapsLabel>
                  <span
                    className={`text-[14px] font-bold ${
                      editor.key1 !== null ? 'text-accent' : 'text-muted'
                    }`}
                  >
                    {keyLabelOf(editor.key1)}
                  </span>
                </button>

                <DksMatrixEditor
                  keycodes={editor.dksKeycodes}
                  bitmap={editor.dksBitmap}
                  bottomOutMm={editor.dksBottomOutMm}
                  maxTravelMm={editor.key1 !== null ? getTravelMm(editor.key1) : 3.5}
                  pickingRow={editor.dksPickingRow}
                  formatKeycode={(code) => formatKeycode(code)}
                  onSelectPickRow={(rowIdx) =>
                    setEditor({ ...editor, dksPickingRow: rowIdx, pickingTrigger: false })
                  }
                  onChangeKeycodes={(next) => setEditor({ ...editor, dksKeycodes: next })}
                  onChangeBitmap={(next) => setEditor({ ...editor, dksBitmap: next })}
                  onChangeBottomOutMm={(mm) => setEditor({ ...editor, dksBottomOutMm: mm })}
                  disabled={savingDraft}
                />

                {editor.dksPickingRow !== null && (
                  <KeycodePickerInline
                    title={`Select output keycode for DKS Row ${editor.dksPickingRow + 1}`}
                    selectedCode={editor.dksKeycodes[editor.dksPickingRow]}
                    onClose={() => setEditor({ ...editor, dksPickingRow: null })}
                    onSelect={(code) => {
                      const row = editor.dksPickingRow!;
                      const nextKc = [...editor.dksKeycodes] as [number, number, number, number];
                      const nextBmp = [...editor.dksBitmap] as [number, number, number, number];
                      nextKc[row] = code;
                      if (nextBmp[row] === 0 && code !== 0) {
                        nextBmp[row] = 0b10_00_00_01;
                      }
                      setEditor({
                        ...editor,
                        dksKeycodes: nextKc,
                        dksBitmap: nextBmp,
                        dksPickingRow: null,
                      });
                    }}
                  />
                )}
              </div>
            )}

            {/* Mod-Tap Editor */}
            {editor.kind === 'mt' && (
              <div className="flex flex-col gap-3.5">
                <button
                  type="button"
                  onClick={() =>
                    setEditor({ ...editor, pickingTrigger: true, mtPickingAction: null })
                  }
                  className={`flex flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                    editor.pickingTrigger
                      ? 'border-accent bg-[#191E28]'
                      : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                  }`}
                >
                  <CapsLabel>Trigger Key (click keyboard above to assign)</CapsLabel>
                  <span
                    className={`text-[14px] font-bold ${
                      editor.key1 !== null ? 'text-accent' : 'text-muted'
                    }`}
                  >
                    {keyLabelOf(editor.key1)}
                  </span>
                </button>

                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <button
                    type="button"
                    onClick={() =>
                      setEditor({
                        ...editor,
                        mtPickingAction: editor.mtPickingAction === 'tap' ? null : 'tap',
                        pickingTrigger: false,
                      })
                    }
                    className={`flex flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                      editor.mtPickingAction === 'tap'
                        ? 'border-accent bg-[#191E28]'
                        : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                    }`}
                  >
                    <CapsLabel>Tap action</CapsLabel>
                    <span className="text-[14px] font-semibold text-ink">
                      {editor.mtTapCode ? formatKeycode(editor.mtTapCode) : 'Click to choose'}
                    </span>
                  </button>

                  <button
                    type="button"
                    onClick={() =>
                      setEditor({
                        ...editor,
                        mtPickingAction: editor.mtPickingAction === 'hold' ? null : 'hold',
                        pickingTrigger: false,
                      })
                    }
                    className={`flex flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                      editor.mtPickingAction === 'hold'
                        ? 'border-accent bg-[#191E28]'
                        : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                    }`}
                  >
                    <CapsLabel>Hold action</CapsLabel>
                    <span className="text-[14px] font-semibold text-ink">
                      {editor.mtHoldCode ? formatKeycode(editor.mtHoldCode) : 'Click to choose'}
                    </span>
                  </button>
                </div>

                {editor.mtPickingAction && (
                  <KeycodePickerInline
                    title={
                      editor.mtPickingAction === 'tap'
                        ? 'Choose Tap Action keycode'
                        : 'Choose Hold Action keycode'
                    }
                    selectedCode={
                      editor.mtPickingAction === 'tap' ? editor.mtTapCode : editor.mtHoldCode
                    }
                    onClose={() => setEditor({ ...editor, mtPickingAction: null })}
                    onSelect={(code) =>
                      setEditor({
                        ...editor,
                        mtTapCode: editor.mtPickingAction === 'tap' ? code : editor.mtTapCode,
                        mtHoldCode: editor.mtPickingAction === 'hold' ? code : editor.mtHoldCode,
                        mtPickingAction: null,
                      })
                    }
                  />
                )}

                {/* Tapping Term (flat divider section) */}
                <div className="flex flex-col gap-2.5 border-t border-[#1E2430] pt-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div>
                      <div className="text-[13px] font-semibold text-ink">Tapping term</div>
                      <div className="text-[11.5px] text-muted">
                        Hold longer than this window to trigger the Hold action.
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      <Button
                        size="sm"
                        disabled={editor.mtTermMs <= 50}
                        onClick={() =>
                          setEditor({ ...editor, mtTermMs: Math.max(50, editor.mtTermMs - 10) })
                        }
                      >
                        −10
                      </Button>
                      <span className="w-16 text-center font-mono text-[13.5px] font-bold text-accent tabular-nums">
                        {editor.mtTermMs} ms
                      </span>
                      <Button
                        size="sm"
                        disabled={editor.mtTermMs >= 1000}
                        onClick={() =>
                          setEditor({ ...editor, mtTermMs: Math.min(1000, editor.mtTermMs + 10) })
                        }
                      >
                        +10
                      </Button>
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-[11px] text-muted">Presets:</span>
                    {MT_TERM_PRESETS.map((ms) => (
                      <button
                        key={ms}
                        type="button"
                        onClick={() => setEditor({ ...editor, mtTermMs: ms })}
                        className={`rounded px-2 py-0.5 font-mono text-[11px] transition-colors cursor-pointer ${
                          editor.mtTermMs === ms
                            ? 'bg-accent text-on-accent font-bold'
                            : 'bg-[#0E1116] text-body border border-[#1E2430] hover:text-ink'
                        }`}
                      >
                        {ms} ms
                      </button>
                    ))}
                  </div>
                </div>

                {/* Hold on other key press */}
                <label className="flex items-center justify-between gap-3 border-t border-[#1E2430] pt-3 cursor-pointer">
                  <div>
                    <div className="text-[13px] font-semibold text-ink">
                      Hold on other key press
                    </div>
                    <div className="text-[11.5px] text-muted">
                      Immediately activate Hold if another key is pressed before the tapping term
                      expires.
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={editor.mtHoldOnOther}
                    onChange={(e) => setEditor({ ...editor, mtHoldOnOther: e.target.checked })}
                    className="h-4 w-4 accent-[var(--accent)] cursor-pointer"
                  />
                </label>
              </div>
            )}

            {/* Toggle Key Editor */}
            {editor.kind === 'tgl' && (
              <div className="flex flex-col gap-3.5">
                <button
                  type="button"
                  onClick={() =>
                    setEditor({ ...editor, pickingTrigger: true, tglPickingAction: false })
                  }
                  className={`flex flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                    editor.pickingTrigger
                      ? 'border-accent bg-[#191E28]'
                      : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                  }`}
                >
                  <CapsLabel>Trigger Key (click keyboard above to assign)</CapsLabel>
                  <span
                    className={`text-[14px] font-bold ${
                      editor.key1 !== null ? 'text-accent' : 'text-muted'
                    }`}
                  >
                    {keyLabelOf(editor.key1)}
                  </span>
                </button>

                <button
                  type="button"
                  onClick={() =>
                    setEditor({
                      ...editor,
                      tglPickingAction: !editor.tglPickingAction,
                      pickingTrigger: false,
                    })
                  }
                  className={`flex flex-col gap-0.5 rounded-lg border px-3 py-2 text-left transition-colors cursor-pointer ${
                    editor.tglPickingAction
                      ? 'border-accent bg-[#191E28]'
                      : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                  }`}
                >
                  <CapsLabel>Key to hold on tap</CapsLabel>
                  <span className="text-[14px] font-semibold text-ink">
                    {editor.tglCode ? formatKeycode(editor.tglCode) : 'Click to choose'}
                  </span>
                </button>

                {editor.tglPickingAction && (
                  <KeycodePickerInline
                    title="Choose keycode to latch"
                    selectedCode={editor.tglCode}
                    onClose={() => setEditor({ ...editor, tglPickingAction: false })}
                    onSelect={(code) =>
                      setEditor({ ...editor, tglCode: code, tglPickingAction: false })
                    }
                  />
                )}

                <p className="border-t border-[#1E2430] pt-3 text-[12px] leading-relaxed text-muted">
                  A short press holds the key down. The next short press releases it. Holding past{' '}
                  {editor.tglTermMs} ms acts like a normal hold and release.
                </p>
              </div>
            )}

            {/* Editor Footer */}
            <div className="flex items-center justify-end gap-2.5 border-t border-[#1E2430] pt-3">
              <Button variant="secondary" onClick={() => setEditor(null)}>
                Cancel
              </Button>
              <Button variant="primary" icon="check" disabled={!canSaveEditor} onClick={commitEditor}>
                {editor.editSlot !== null ? 'Update slot in draft' : 'Save to draft'}
              </Button>
            </div>
          </Card>
        )}

        {/* RIGHT CARD: 32-Slot Active Advanced Keys Manager */}
        <Card className="flex flex-col gap-3">
          <div className="flex items-center justify-between gap-2">
            <CardTitle>Active advanced keys</CardTitle>
            <StatusPill
              tone={isFull ? 'warn' : usedCount > 0 ? 'accent' : 'neutral'}
              dot={false}
              className="font-mono"
            >
              {usedCount} / {maxSlots}
            </StatusPill>
          </div>

          {/* 32-Slot Budget Meter */}
          <div className="flex flex-col gap-1">
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-track">
              <div
                className="h-full rounded-full transition-[width] duration-150"
                style={{
                  width: `${slotPct.toFixed(1)}%`,
                  backgroundColor: isFull ? '#F5B841' : 'var(--accent)',
                }}
              />
            </div>
            <div className="flex justify-between font-mono text-[10.5px] text-muted">
              <span>{usedCount} used</span>
              <span>{maxSlots - usedCount} free</span>
            </div>
          </div>

          {/* Slot List */}
          {activeSlots.length === 0 ? (
            <div className="py-8 text-center">
              <p className="text-[13px] font-medium text-body">No advanced keys configured yet.</p>
              <p className="mt-1 text-[12px] text-muted">
                Select one from the list on the left to add it.
              </p>
            </div>
          ) : (
            <div className="flex max-h-[460px] flex-col gap-2 overflow-y-auto pr-1">
              {activeSlots.map(({ slotIdx, ak }) => {
                const badge = slotBadge(ak.data);
                const travel = getTravelMm(ak.key);
                const isEditing = editor?.editSlot === slotIdx;
                const isSlotDirty =
                  liveStatus !== null &&
                  !sameAdvancedKey(liveStatus.advancedKeys[slotIdx], ak);

                return (
                  <div
                    key={slotIdx}
                    onClick={() => openSlotForEdit(slotIdx, ak)}
                    role="button"
                    tabIndex={0}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        openSlotForEdit(slotIdx, ak);
                      }
                    }}
                    className={`group flex items-center gap-3 rounded-lg border px-3 py-2.5 transition-colors cursor-pointer ${
                      isEditing
                        ? 'border-accent bg-[#191E28]'
                        : isSlotDirty
                        ? 'border-accent/60 bg-[#0E1116] hover:bg-[#191E28]'
                        : 'border-[#1E2430] bg-[#0E1116] hover:border-accent/60 hover:bg-[#191E28]'
                    }`}
                  >
                    <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[#272E3D] bg-[#191E28]">
                      <Icon name={badge.icon} size={17} className="text-accent" />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="truncate text-[13px] font-semibold text-ink">
                          {badge.title}
                        </span>
                        <span className="font-mono text-[10px] text-muted">
                          #{slotIdx + 1}
                        </span>
                        {isSlotDirty && (
                          <span
                            className="h-1.5 w-1.5 shrink-0 rounded-full bg-accent"
                            title="Unsaved draft change"
                          />
                        )}
                      </div>
                      <div className="truncate font-mono text-[11px] text-muted">
                        {slotDescription(ak, travel)}
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={savingDraft}
                      aria-label={
                        confirmDeleteSlot === slotIdx
                          ? `Confirm delete slot ${slotIdx + 1}`
                          : `Delete slot ${slotIdx + 1}`
                      }
                      title={
                        confirmDeleteSlot === slotIdx
                          ? 'Click again to delete this slot'
                          : `Delete slot ${slotIdx + 1}`
                      }
                      onClick={(e) => {
                        e.stopPropagation();
                        if (confirmDeleteSlot !== slotIdx) {
                          setConfirmDeleteSlot(slotIdx);
                          return;
                        }
                        setConfirmDeleteSlot(null);
                        deleteSlot(slotIdx);
                      }}
                      className={
                        confirmDeleteSlot === slotIdx
                          ? 'flex h-7 px-2 shrink-0 items-center justify-center rounded-md border border-bad bg-bad text-[11px] font-semibold text-white cursor-pointer'
                          : 'flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-transparent text-muted hover:border-bad-border hover:bg-bad-bg hover:text-bad cursor-pointer'
                      }
                    >
                      {confirmDeleteSlot === slotIdx ? (
                        'Delete?'
                      ) : (
                        <Icon name="trash" size={14} />
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          <div className="border-t border-[#1E2430] pt-2.5 text-[11.5px] text-muted">
            All {KEYS_61.length} keys share 32 active slots per profile, including on-key macros.
            Edits stay in your draft until you save.
          </div>
        </Card>
      </div>
    </div>
  );
}

export default AdvancedKeysView;
