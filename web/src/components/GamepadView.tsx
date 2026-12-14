import { useEffect, useMemo, useState } from 'react';
import { HELP_POPOVERS } from '@/data/helpContent';
import {
  GAMEPAD_BUTTON_OPTIONS,
  formatGamepadButton,
  type GamepadButtonOption,
} from '@/data/keycodes';
import { KEY_COUNT, keyByIndex } from '@/layout/keys61';
import { hexToRgba } from '@/theme/tokens';
import { useStudio, useTelemetry } from '@/state/studioStore';
import { Keyboard61, type KeyVisualMeta } from '@/components/Keyboard61';
import {
  Button,
  CapsLabel,
  Card,
  CardTitle,
  HelpDot,
  SegmentedControl,
  StatusPill,
  Switch,
} from '@/components/ui';
import { CurveEditor, type AnalogCurve } from '@/components/gamepad/CurveEditor';
import {
  VirtualGamepadTester,
  computeLiveGamepadState,
} from '@/components/gamepad/VirtualGamepadTester';

const GP_DRAG_MIME = 'application/x-leiifa-gamepad-btn';

type MappingGroupTab = 'sticks-triggers' | 'face-dpad' | 'shoulders-system';

const MAPPING_GROUP_OPTIONS: readonly { value: MappingGroupTab; label: string }[] = [
  { value: 'sticks-triggers', label: 'Sticks & triggers' },
  { value: 'face-dpad', label: 'Face & D-pad' },
  { value: 'shoulders-system', label: 'Shoulders & system' },
];

const FACE_BTNS = [1, 2, 3, 4] as const;
const DPAD_BTNS = [5, 6, 7, 8] as const;
const SHOULDER_BTNS = [14, 15, 12, 13] as const;
const SYSTEM_BTNS = [9, 10, 11, 0] as const;
const LSTICK_BTNS = [16, 17, 18, 19] as const;
const RSTICK_BTNS = [20, 21, 22, 23] as const;
const TRIGGER_BTNS = [24, 25] as const;

const FACE_DOT_COLOR: Record<number, string> = {
  1: '#22C55E', // A
  2: '#EF4444', // B
  3: '#3B82F6', // X
  4: '#EAB308', // Y
};

function ToggleRow({
  label,
  description,
  checked,
  disabled,
  onChange,
  last = false,
}: {
  label: string;
  description: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (next: boolean) => void;
  last?: boolean;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-3 py-2.5 ${
        last ? '' : 'border-b border-line-subtle'
      }`}
    >
      <div className="min-w-0">
        <div className="text-[12.5px] font-semibold text-ink">{label}</div>
        <div className="text-[11px] text-muted">{description}</div>
      </div>
      <Switch
        label={label}
        checked={checked}
        disabled={disabled}
        onChange={onChange}
      />
    </div>
  );
}

export function GamepadView() {
  const {
    draft,
    dirtyKeys,
    selectedKeys,
    handleKeyClick,
    selectWasdKeys,
    selectAllKeys,
    clearKeySelection,
    boardFinish,
    accentHex,
    localPrefs,
    isPolling,
    source,
    demoKeyPressStart,
    demoKeyPressEnd,
    mutateDraft,
    addToast,
    savingDraft,
  } = useStudio();
  const { depthsMm, analogSamples } = useTelemetry();

  const [mappingGroup, setMappingGroup] = useState<MappingGroupTab>('sticks-triggers');
  const [confirmClearAll, setConfirmClearAll] = useState(false);

  const rawDepths = useMemo(() => {
    if (analogSamples.length === KEY_COUNT) {
      return analogSamples.map((s) => s.distance);
    }
    const out = new Array<number>(KEY_COUNT).fill(0);
    for (let i = 0; i < KEY_COUNT; i++) {
      const travel = localPrefs.switchTravelMm[i] ?? 3.5;
      const mm = depthsMm[i] ?? 0;
      out[i] = Math.min(255, Math.max(0, Math.round((mm / Math.max(0.1, travel)) * 255)));
    }
    return out;
  }, [analogSamples, depthsMm, localPrefs.switchTravelMm]);

  const gamepadButtons = draft?.gamepadButtons ?? [];
  const gpOptions = draft?.gamepadOptions;

  const liveGamepad = useMemo(() => {
    if (!gpOptions) {
      return {
        lx: 0,
        ly: 0,
        rx: 0,
        ry: 0,
        lt: 0,
        rt: 0,
        maxAnalogRaw: 0,
        activeButtons: new Set<number>(),
      };
    }
    return computeLiveGamepadState(rawDepths, gamepadButtons, {
      analogCurve: gpOptions.analogCurve,
      squareJoystick: gpOptions.squareJoystick,
      snappyJoystick: gpOptions.snappyJoystick,
    });
  }, [gamepadButtons, gpOptions, rawDepths]);

  const boundCount = useMemo(
    () => gamepadButtons.filter((b) => b !== 0).length,
    [gamepadButtons],
  );

  useEffect(() => {
    if (!confirmClearAll) return;
    if (boundCount === 0 || savingDraft) {
      setConfirmClearAll(false);
      return;
    }
    const timer = window.setTimeout(() => setConfirmClearAll(false), 3500);
    return () => window.clearTimeout(timer);
  }, [boundCount, confirmClearAll, savingDraft]);

  const keyMeta = useMemo(() => {
    const meta: (KeyVisualMeta | undefined)[] = new Array(KEY_COUNT).fill(undefined);
    for (let i = 0; i < KEY_COUNT; i++) {
      const bid = gamepadButtons[i] ?? 0;
      if (bid !== 0) {
        const badge = formatGamepadButton(bid, true);
        const isAnalog = bid >= 16 && bid <= 25;
        meta[i] = {
          advBadge: badge,
          highlighted: true,
          tintColor: isAnalog ? hexToRgba(accentHex, 0.24) : 'rgba(56, 189, 248, 0.24)',
        };
      }
    }
    return meta;
  }, [accentHex, gamepadButtons]);

  if (!draft || !gpOptions) {
    return (
      <Card>
        <CardTitle icon="keyboard">Analog gamepad</CardTitle>
        <p className="mt-2 text-[13px] text-muted">
          Connect MAD60 HE V2 running LeiifaMLv2 or enter Demo mode to configure Xbox analog
          sticks, triggers, and the 4-point response curve.
        </p>
      </Card>
    );
  }

  const targetKeys = selectedKeys.size > 0 ? Array.from(selectedKeys) : [];
  const hasSelection = targetKeys.length > 0;
  const mappingDisabled = savingDraft || !hasSelection;

  const singleSelectedBid =
    targetKeys.length === 1 ? gamepadButtons[targetKeys[0]] ?? 0 : null;

  const assignButtonToKeys = (keys: readonly number[], bid: number) => {
    if (savingDraft || keys.length === 0) return;
    const label =
      bid === 0
        ? `Cleared gamepad binding on ${keys.length} ${keys.length === 1 ? 'key' : 'keys'}`
        : `Bound ${formatGamepadButton(bid)} to ${
            keys.length === 1 ? keyByIndex(keys[0])?.shortLabel ?? `#${keys[0]}` : `${keys.length} keys`
          }`;
    mutateDraft((d) => {
      for (const k of keys) {
        if (k >= 0 && k < KEY_COUNT) {
          d.gamepadButtons[k] = bid;
        }
      }
    }, label);
  };

  const applyWasdPreset = () => {
    if (savingDraft) return;
    mutateDraft((d) => {
      d.gamepadButtons[16] = 16;
      d.gamepadButtons[30] = 17;
      d.gamepadButtons[29] = 18;
      d.gamepadButtons[31] = 19;
      d.gamepadButtons[15] = 24;
      d.gamepadButtons[17] = 25;
      d.gamepadButtons[56] = 1;
      d.gamepadButtons[41] = 14;
    }, 'Applied WASD Left Stick and Q/E triggers preset');
    addToast('ok', 'WASD stick preset staged', 'W/A/S/D mapped to Left Stick, Q/E to LT/RT, Space to A.');
  };

  const handleClearAllClick = () => {
    if (savingDraft || boundCount === 0) return;
    if (!confirmClearAll) {
      setConfirmClearAll(true);
      return;
    }
    setConfirmClearAll(false);
    mutateDraft((d) => {
      d.gamepadButtons = new Array<number>(KEY_COUNT).fill(0);
    }, 'Cleared all gamepad key bindings');
  };

  const handleCurveChange = (nextCurve: AnalogCurve) => {
    mutateDraft(
      (d) => {
        d.gamepadOptions.analogCurve = [
          [nextCurve[0][0], nextCurve[0][1]],
          [nextCurve[1][0], nextCurve[1][1]],
          [nextCurve[2][0], nextCurve[2][1]],
          [nextCurve[3][0], nextCurve[3][1]],
        ];
      },
      'Updated analog response curve',
      { mergeIntoLast: true },
    );
  };

  const renderPaletteRow = (ids: readonly number[]) => (
    <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
      {ids.map((id) => {
        const opt: GamepadButtonOption | undefined = GAMEPAD_BUTTON_OPTIONS[id];
        if (!opt) return null;
        const isBound = singleSelectedBid === id && id !== 0;
        const faceColor = FACE_DOT_COLOR[id];

        return (
          <button
            key={id}
            type="button"
            disabled={mappingDisabled}
            draggable={!mappingDisabled}
            onDragStart={(e) => {
              e.dataTransfer.setData(GP_DRAG_MIME, String(id));
              e.dataTransfer.effectAllowed = 'copy';
            }}
            onClick={() => assignButtonToKeys(targetKeys, id)}
            title={
              !hasSelection
                ? 'Select a key on the keyboard above first'
                : id === 0
                ? 'Clear binding on selected key(s)'
                : `Assign ${opt.label} to selected key(s)`
            }
            className={`flex h-9 items-center justify-center gap-1.5 rounded-md border px-2 text-[12px] font-medium transition-colors ${
              mappingDisabled
                ? 'border-line-subtle bg-field text-muted opacity-45 cursor-not-allowed'
                : isBound
                ? 'border-accent bg-panel-hi text-accent font-semibold cursor-pointer'
                : id === 0
                ? 'border-line-subtle bg-field text-muted hover:border-line hover:bg-panel-hi hover:text-ink cursor-pointer'
                : 'border-line-subtle bg-field text-ink hover:border-accent hover:bg-panel-hi cursor-pointer'
            }`}
          >
            {faceColor && (
              <span
                className="h-2.5 w-2.5 shrink-0 rounded-full"
                style={{ backgroundColor: faceColor }}
              />
            )}
            {opt.isAnalog && (
              <span
                className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                  isBound ? 'bg-accent' : 'bg-muted'
                }`}
              />
            )}
            <span className="truncate">{id === 0 ? 'Clear' : opt.label}</span>
          </button>
        );
      })}
    </div>
  );

  const gpHelpText = HELP_POPOVERS.gamepadAnalog.paragraphs.join(' ');
  const targetChipText = !hasSelection
    ? null
    : targetKeys.length === 1
    ? `Targeting: ${keyByIndex(targetKeys[0])?.shortLabel ?? `#${targetKeys[0]}`}`
    : `Targeting: ${targetKeys.length} keys`;

  return (
    <div className="flex flex-col gap-4">
      {/* Unboxed Floating Keyboard Centerpiece directly on #0D0F13 */}
      <div className="mx-auto w-full max-w-[880px] pt-1">
        <Keyboard61
          mode="gamepad"
          finish={boardFinish}
          accentHex={accentHex}
          depthsMm={depthsMm}
          perKeyTravelMm={localPrefs.switchTravelMm}
          keyMeta={keyMeta}
          selectedKeys={selectedKeys}
          dirtyKeys={dirtyKeys}
          onKeyClick={handleKeyClick}
          onKeyDrop={(keyIdx, dt) => {
            const raw = dt.getData(GP_DRAG_MIME);
            if (!raw) return;
            const bid = Number.parseInt(raw, 10);
            if (Number.isInteger(bid) && bid >= 0 && bid <= 25) {
              assignButtonToKeys([keyIdx], bid);
            }
          }}
          onKeyPressStart={source === 'demo' ? demoKeyPressStart : undefined}
          onKeyPressEnd={source === 'demo' ? demoKeyPressEnd : undefined}
        />
      </div>

      {/* Exact Desktop Single-Line Section Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-line-subtle bg-[#12161E] px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-2.5 min-w-0">
          <div className="flex items-center gap-2">
            <span className="text-[14px] font-semibold tracking-[-0.01em] text-ink">
              Analog gamepad
            </span>
            <HelpDot title={gpHelpText} />
          </div>
          <span className="h-4 w-px bg-line-subtle" aria-hidden="true" />
          <span className="text-[12.5px] text-muted truncate">
            Select keys above to map, or drag a controller button onto a keycap.
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <StatusPill tone={draft.options.xinputEnabled ? 'ok' : 'neutral'}>
            {draft.options.xinputEnabled ? 'XInput On' : 'XInput Off'}
          </StatusPill>
          <span className="h-4 w-px bg-line-subtle mx-0.5" aria-hidden="true" />
          <button
            type="button"
            onClick={selectWasdKeys}
            className="rounded-md px-2 py-1 text-[11.5px] font-medium text-body hover:bg-panel-hi hover:text-ink cursor-pointer"
          >
            WASD
          </button>
          <button
            type="button"
            onClick={selectAllKeys}
            className="rounded-md px-2 py-1 text-[11.5px] font-medium text-body hover:bg-panel-hi hover:text-ink cursor-pointer"
          >
            All
          </button>
          <button
            type="button"
            onClick={clearKeySelection}
            className="rounded-md px-2 py-1 text-[11.5px] font-medium text-muted hover:bg-panel-hi hover:text-ink cursor-pointer"
          >
            Clear
          </button>
        </div>
      </div>

      {/* Split Layout: Left Options + Live Tester | Right Mapping Palette + SVG Curve */}
      <div className="grid grid-cols-1 items-start gap-4 xl:grid-cols-[352px_minmax(0,1fr)]">
        {/* LEFT COLUMN: Flat Single-Layer Card */}
        <Card className="flex flex-col gap-4">
          <div className="flex items-start justify-between gap-3">
            <div>
              <h3 className="text-[14.5px] font-semibold text-ink">Enable gamepad</h3>
              <p className="mt-0.5 text-[12.5px] leading-relaxed text-muted">
                Map magnetic key travel to Xbox controller sticks and analog triggers.
              </p>
            </div>
            <Switch
              label="Enable XInput Gamepad"
              checked={draft.options.xinputEnabled}
              disabled={savingDraft}
              className="mt-0.5"
              onChange={() =>
                mutateDraft((d) => {
                  d.options.xinputEnabled = !d.options.xinputEnabled;
                }, `${draft.options.xinputEnabled ? 'Disabled' : 'Enabled'} XInput Gamepad`)
              }
            />
          </div>

          {/* Gamepad Mode Options (flat hairline rows directly on card) */}
          <div className="border-t border-line-subtle pt-1">
            <ToggleRow
              label="Enable keyboard keys"
              description="Keep normal typing active alongside gamepad output."
              checked={gpOptions.keyboardEnabled}
              disabled={savingDraft}
              onChange={() =>
                mutateDraft((d) => {
                  d.gamepadOptions.keyboardEnabled = !d.gamepadOptions.keyboardEnabled;
                }, 'Toggled Gamepad keyboard passthrough')
              }
            />
            <ToggleRow
              label="Override mapped keys"
              description="Stop normal key output on keys mapped to controller buttons."
              checked={gpOptions.gamepadOverride}
              disabled={savingDraft}
              onChange={() =>
                mutateDraft((d) => {
                  d.gamepadOptions.gamepadOverride = !d.gamepadOptions.gamepadOverride;
                }, 'Toggled Gamepad key override')
              }
            />
            <ToggleRow
              label="Square joystick gate"
              description="Allow full diagonal corners instead of a circular stick boundary."
              checked={gpOptions.squareJoystick}
              disabled={savingDraft}
              onChange={() =>
                mutateDraft((d) => {
                  d.gamepadOptions.squareJoystick = !d.gamepadOptions.squareJoystick;
                }, 'Toggled Square joystick gate')
              }
            />
            <ToggleRow
              label="Snappy opposing axes"
              description="When opposing stick keys are pressed together, use whichever key is pressed deeper."
              checked={gpOptions.snappyJoystick}
              disabled={savingDraft}
              last
              onChange={() =>
                mutateDraft((d) => {
                  d.gamepadOptions.snappyJoystick = !d.gamepadOptions.snappyJoystick;
                }, 'Toggled Snappy joystick axes')
              }
            />
          </div>

          {/* Live Virtual Gamepad Tester (flat hairline section) */}
          <VirtualGamepadTester
            state={liveGamepad}
            squareJoystick={gpOptions.squareJoystick}
            isLive={isPolling}
            xinputEnabled={draft.options.xinputEnabled}
          />

          {/* Quick Actions */}
          <div className="flex gap-2 border-t border-line-subtle pt-3.5">
            <Button
              variant="primary"
              size="sm"
              className="flex-1"
              disabled={savingDraft}
              onClick={applyWasdPreset}
            >
              WASD to Left Stick
            </Button>
            <Button
              variant={confirmClearAll ? 'danger' : 'secondary'}
              size="sm"
              className="flex-1"
              disabled={savingDraft || boundCount === 0}
              onClick={handleClearAllClick}
            >
              {confirmClearAll ? 'Confirm clear all?' : 'Clear all'}
            </Button>
          </div>
        </Card>

        {/* RIGHT COLUMN */}
        <div className="flex flex-col gap-4">
          {/* Controller Mapping Palette */}
          <Card className="flex flex-col gap-3.5">
            <CardTitle
              subtitle="Click to assign to the selected key(s) or drag onto any keycap above."
              action={
                <div className="flex flex-wrap items-center justify-end gap-1.5">
                  {targetChipText && (
                    <StatusPill tone="accent" dot={false} className="font-mono">
                      {targetChipText}
                    </StatusPill>
                  )}
                  <StatusPill
                    tone={boundCount > 0 ? 'ok' : 'neutral'}
                    dot={false}
                    className="font-mono"
                  >
                    {boundCount} mapped
                  </StatusPill>
                </div>
              }
            >
              Controller mapping
            </CardTitle>

            {!hasSelection && (
              <div className="rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px] text-muted">
                Select a key on the keyboard above to assign a controller button
              </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2">
              <SegmentedControl
                value={mappingGroup}
                options={MAPPING_GROUP_OPTIONS}
                onChange={setMappingGroup}
                size="sm"
              />
              {mappingGroup === 'sticks-triggers' && (
                <span className="text-[11px] text-muted">
                  Shaped by response curve below
                </span>
              )}
            </div>

            {mappingGroup === 'sticks-triggers' && (
              <div className="flex flex-col gap-2">
                <CapsLabel>Analog sticks &amp; triggers</CapsLabel>
                {renderPaletteRow(LSTICK_BTNS)}
                {renderPaletteRow(RSTICK_BTNS)}
                <div className="grid grid-cols-2 gap-1.5">
                  {TRIGGER_BTNS.map((id) => {
                    const isBound = singleSelectedBid === id;
                    return (
                      <button
                        key={id}
                        type="button"
                        disabled={mappingDisabled}
                        draggable={!mappingDisabled}
                        onDragStart={(e) => {
                          e.dataTransfer.setData(GP_DRAG_MIME, String(id));
                          e.dataTransfer.effectAllowed = 'copy';
                        }}
                        onClick={() => assignButtonToKeys(targetKeys, id)}
                        className={`flex h-9 items-center justify-center gap-2 rounded-md border px-3 text-[12px] font-medium transition-colors ${
                          mappingDisabled
                            ? 'border-line-subtle bg-field text-muted opacity-45 cursor-not-allowed'
                            : isBound
                            ? 'border-accent bg-panel-hi text-accent font-semibold cursor-pointer'
                            : 'border-line-subtle bg-field text-ink hover:border-accent hover:bg-panel-hi cursor-pointer'
                        }`}
                      >
                        <span
                          className={`h-2 w-2 rounded-full ${isBound ? 'bg-accent' : 'bg-muted'}`}
                        />
                        <span>
                          {id === 24 ? 'LT · Left Trigger (Analog)' : 'RT · Right Trigger (Analog)'}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            {mappingGroup === 'face-dpad' && (
              <div className="flex flex-col gap-2">
                <CapsLabel>Face buttons &amp; D-pad</CapsLabel>
                {renderPaletteRow(FACE_BTNS)}
                {renderPaletteRow(DPAD_BTNS)}
              </div>
            )}

            {mappingGroup === 'shoulders-system' && (
              <div className="flex flex-col gap-2">
                <CapsLabel>Shoulders, stick clicks &amp; system</CapsLabel>
                {renderPaletteRow(SHOULDER_BTNS)}
                {renderPaletteRow(SYSTEM_BTNS)}
              </div>
            )}
          </Card>

          {/* Interactive SVG 4-Point Response Curve Card */}
          <Card className="flex flex-col gap-3">
            <CardTitle subtitle="Maps magnetic key travel from 0 to 100% to stick and trigger output.">
              Analog response curve
            </CardTitle>
            <CurveEditor
              curve={gpOptions.analogCurve}
              onChange={handleCurveChange}
              liveInputRaw={liveGamepad.maxAnalogRaw}
              disabled={savingDraft}
            />
          </Card>
        </div>
      </div>
    </div>
  );
}

export default GamepadView;
