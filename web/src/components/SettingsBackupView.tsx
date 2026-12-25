import { useEffect, useRef, useState } from 'react';
import {
  HEALTH_FEAT_FLAGS,
  LIBHMK_LIMITS,
  formatLibhmkVersion,
  parseAndValidateLibhmkBackup,
  summarizeLibhmkBackup,
  type LibhmkBackupValidationResult,
} from '@/hid';
import { HELP_POPOVERS } from '@/data/helpContent';
import {
  ACCENT_PRESETS,
  BOARD_FINISHES,
  COLORS,
  PROFILE_ICON_CATALOG,
  contrastRatio,
  isAccentContrastSafe,
  normalizeProfileIcon,
  resolveProfileIconGlyph,
  type BoardFinishId,
} from '@/theme/tokens';
import { useStudio } from '@/state/studioStore';
import { Icon } from '@/components/Icon';
import {
  Button,
  CapsLabel,
  Card,
  CardTitle,
  HelpDot,
  InfoBox,
  MiniKeyboard,
  SegmentedControl,
  SpecRow,
  StatusPill,
  Switch,
} from '@/components/ui';

const PROFILE_DOT_COLORS = ['#6366F1', '#38BDF8', '#34D399', '#C084FC'] as const;

export function SettingsBackupView() {
  const {
    draft,
    source,
    mode,
    deviceName,
    boardFinish,
    setBoardFinish,
    accentHex,
    setAccentHex,
    resetAccent,
    localPrefs,
    updateProfileMeta,
    mutateDraft,
    switchProfile,
    duplicateProfile,
    resetProfile,
    rebootKeyboard,
    healthBusy,
    refreshBoardHealth,
    exportCustomBackup,
    loadCustomBackupIntoDraft,
    restoreCustomBackupToKeyboard,
    setReviewModalOpen,
    setActiveTab,
    addToast,
    savingDraft,
    isDirty,
    diff,
  } = useStudio();

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [hexInput, setHexInput] = useState(accentHex);
  const [hexContrastError, setHexContrastError] = useState<string | null>(null);
  useEffect(() => {
    setHexInput(accentHex);
    setHexContrastError(null);
  }, [accentHex]);

  const [exporting, setExporting] = useState(false);
  const [exportStatus, setExportStatus] = useState<string | null>(null);
  const [dragActive, setDragActive] = useState(false);
  const [importFileName, setImportFileName] = useState<string | null>(null);
  const [importPreview, setImportPreview] = useState<LibhmkBackupValidationResult | null>(null);
  const [restoreLocalPrefs, setRestoreLocalPrefs] = useState(true);
  const [restoringAllProfiles, setRestoringAllProfiles] = useState(false);
  const [restoreAllStatus, setRestoreAllStatus] = useState<string | null>(null);
  const [confirmRestoreAll, setConfirmRestoreAll] = useState(false);
  const [confirmResetProfile, setConfirmResetProfile] = useState(false);
  const [confirmDuplicateDst, setConfirmDuplicateDst] = useState<number | null>(null);
  const [confirmSwitchProfile, setConfirmSwitchProfile] = useState<number | null>(null);
  const [expandedIconProfile, setExpandedIconProfile] = useState<number | null>(0);
  const [busyHardwareOp, setBusyHardwareOp] = useState(false);

  const isCustom = mode === 'custom' && draft !== null;
  const activeProfile = draft?.profile ?? 0;

  useEffect(() => {
    setExpandedIconProfile(activeProfile);
  }, [activeProfile]);

  useEffect(() => {
    if (confirmSwitchProfile === null) return;
    if (!isDirty) {
      setConfirmSwitchProfile(null);
      return;
    }
    const timer = window.setTimeout(() => {
      setConfirmSwitchProfile(null);
    }, 3500);
    return () => window.clearTimeout(timer);
  }, [confirmSwitchProfile, isDirty]);

  useEffect(() => {
    if (!confirmRestoreAll) return;
    const timer = window.setTimeout(() => setConfirmRestoreAll(false), 4000);
    return () => window.clearTimeout(timer);
  }, [confirmRestoreAll]);

  const applyCustomHex = () => {
    const clean = hexInput.trim().startsWith('#') ? hexInput.trim() : `#${hexInput.trim()}`;
    if (!/^#[0-9A-Fa-f]{6}$/.test(clean)) {
      setHexContrastError('Enter a 6-digit hex code like #F3D660.');
      addToast('warn', 'Invalid hex color', 'Enter a 6-digit hex code like #F3D660.');
      setHexInput(accentHex);
      return;
    }
    const upper = clean.toUpperCase();
    if (!isAccentContrastSafe(upper)) {
      const ratio = contrastRatio(upper, COLORS.panel);
      const warning = `Too dark (${ratio.toFixed(1)}:1). Choose a brighter accent (at least 4.5:1 contrast).`;
      setHexContrastError(warning);
      return;
    }
    setHexContrastError(null);
    setAccentHex(upper);
    setHexInput(upper);
  };

  const handleExportBackup = async () => {
    if (!isCustom || exporting) return;
    setExporting(true);
    setExportStatus('Reading all 4 profiles…');
    try {
      await exportCustomBackup((msg) => setExportStatus(msg));
    } finally {
      setExporting(false);
      setExportStatus(null);
    }
  };

  const handleBackupFile = async (file: File) => {
    try {
      const text = await file.text();
      const result = parseAndValidateLibhmkBackup(text);
      setImportFileName(file.name);
      setImportPreview(result);
      if (!result.ok) {
        addToast('bad', 'Backup validation failed', result.errors[0] ?? 'Invalid JSON format.');
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addToast('bad', 'Could not read file', msg);
    }
  };

  const handleLoadBackupIntoDraft = () => {
    if (!importPreview?.ok || !importPreview.backup) return;
    loadCustomBackupIntoDraft(importPreview.backup, restoreLocalPrefs);
    setReviewModalOpen(true);
  };

  const handleRestoreAllFourProfiles = async () => {
    if (!importPreview?.ok || !importPreview.backup || restoringAllProfiles || savingDraft) return;
    if (!confirmRestoreAll) {
      setConfirmRestoreAll(true);
      return;
    }
    setConfirmRestoreAll(false);
    setRestoringAllProfiles(true);
    setRestoreAllStatus('Starting 4-profile restore…');
    try {
      await restoreCustomBackupToKeyboard(
        importPreview.backup,
        restoreLocalPrefs,
        (msg) => setRestoreAllStatus(msg),
      );
    } finally {
      setRestoringAllProfiles(false);
      setRestoreAllStatus(null);
    }
  };

  const handleDuplicate = async (dst: number) => {
    if (confirmDuplicateDst !== dst) {
      setConfirmDuplicateDst(dst);
      return;
    }
    setConfirmDuplicateDst(null);
    setBusyHardwareOp(true);
    try {
      await duplicateProfile(dst, activeProfile);
    } finally {
      setBusyHardwareOp(false);
    }
  };

  const handleResetActiveProfile = async () => {
    if (!confirmResetProfile) {
      setConfirmResetProfile(true);
      return;
    }
    setConfirmResetProfile(false);
    setBusyHardwareOp(true);
    try {
      await resetProfile(activeProfile);
    } finally {
      setBusyHardwareOp(false);
    }
  };

  const handleReboot = async () => {
    setBusyHardwareOp(true);
    try {
      await rebootKeyboard();
    } finally {
      setBusyHardwareOp(false);
    }
  };

  const switchTravelSummary = (travelArr: readonly number[] | undefined): string => {
    if (!travelArr || travelArr.length === 0) return 'Default (3.5 mm)';
    const counts = new Map<string, number>();
    for (const v of travelArr) {
      const k = `${v.toFixed(1)} mm`;
      counts.set(k, (counts.get(k) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([k, n]) => `${n}× ${k}`)
      .join(', ');
  };

  const backupsHelpText = HELP_POPOVERS.backups.paragraphs.join(' ');

  const boardHealth = draft?.health ?? null;
  const measuredScanHz = draft?.measuredScanHz ?? null;
  const healthTempC = boardHealth ? boardHealth.tempDeciC / 10 : null;
  const healthTempTier: { label: string; tone: 'ok' | 'warn' | 'bad' } =
    healthTempC === null
      ? { label: 'Normal', tone: 'ok' }
      : healthTempC < 42.0
        ? { label: 'Cool', tone: 'ok' }
        : healthTempC < 55.0
          ? { label: 'Normal', tone: 'ok' }
          : healthTempC < 68.0
            ? { label: 'Warm', tone: 'warn' }
            : { label: 'Hot', tone: 'bad' };
  const healthVddaV = boardHealth ? boardHealth.vddaMv / 1000 : null;
  const healthLowPower = Boolean(
    boardHealth && (boardHealth.brownoutActive || (healthVddaV !== null && healthVddaV < 3.05)),
  );
  const healthPowerVal =
    boardHealth && healthVddaV !== null
      ? boardHealth.brownoutActive
        ? `${healthVddaV.toFixed(2)} V · Low Power (RGB auto-dimmed)`
        : healthVddaV < 3.05
          ? `${healthVddaV.toFixed(2)} V · Low Power`
          : `${healthVddaV.toFixed(2)} V · Healthy`
      : '';
  const healthScanVal =
    measuredScanHz !== null && Number.isFinite(measuredScanHz) && measuredScanHz > 0
      ? `${Math.round(measuredScanHz).toLocaleString()} Hz (measured)`
      : healthBusy
        ? 'Measuring…'
        : 'Click Refresh to measure';

  return (
    <div className="flex flex-col gap-4">
      {/* Calm Desktop Single-Line Header Bar explaining Onboard Chip vs Browser Local */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#1E2430] bg-[#12161E] px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-2.5 min-w-0">
          <div className="flex items-center gap-2">
            <span className="text-[14px] font-semibold tracking-[-0.01em] text-ink">
              General Settings &amp; Backups
            </span>
            <HelpDot title={backupsHelpText} />
          </div>
          <span className="h-4 w-px bg-[#1E2430]" aria-hidden="true" />
          <span className="text-[12.5px] text-muted">
            Chip options save to onboard flash via Draft · Theme & profile labels stay in browser{' '}
            <code className="font-mono text-body">localStorage</code>
          </span>
        </div>
      </div>

      {/* Row 1: Appearance (localStorage) + Hardware Global Options (Chip) */}
      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-2">
        {/* APPEARANCE CARD (Browser-Local) */}
        <Card className="flex flex-col gap-4">
          <CardTitle
            subtitle="Customize the keyboard look, accent colour, and local profile labels."
            action={<StatusPill tone="neutral" dot={false}>Browser Local</StatusPill>}
          >
            Appearance & Theme
          </CardTitle>

          {/* Board Finish Row (flat) */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#1E2430] pt-3.5">
            <div className="flex items-center gap-3">
              <MiniKeyboard finish={boardFinish} />
              <div>
                <div className="text-[13px] font-semibold text-ink">Keyboard Look</div>
                <div className="text-[11.5px] text-muted">
                  Matches your {BOARD_FINISHES[boardFinish].label} MAD60 HE V2 frame.
                </div>
              </div>
            </div>
            <SegmentedControl<BoardFinishId>
              value={boardFinish}
              onChange={(next) => setBoardFinish(next)}
              options={[
                { value: 'black', label: BOARD_FINISHES.black.label },
                { value: 'white', label: BOARD_FINISHES.white.label },
              ]}
            />
          </div>

          {/* 8 Desktop Accent Presets */}
          <div className="flex flex-col gap-2.5 border-t border-[#1E2430] pt-3.5">
            <div className="flex items-center justify-between">
              <CapsLabel>Accent Colour</CapsLabel>
              <span className="font-mono text-[11px] text-muted">{accentHex}</span>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2">
              {ACCENT_PRESETS.map((preset) => {
                const active = accentHex.toUpperCase() === preset.hex.toUpperCase();
                return (
                  <button
                    key={preset.id}
                    type="button"
                    title={`${preset.name} (${preset.hex})`}
                    aria-label={`Select accent color ${preset.name}`}
                    onClick={() => {
                      setAccentHex(preset.hex);
                      setHexInput(preset.hex);
                    }}
                    className={`flex h-8 w-8 items-center justify-center rounded-full border-2 transition-transform hover:scale-105 cursor-pointer ${
                      active ? 'border-ink scale-105' : 'border-transparent hover:border-ink/60'
                    }`}
                    style={{ backgroundColor: preset.hex }}
                  />
                );
              })}
            </div>

            {/* Custom Hex Input + Default Reset */}
            <div className="mt-1 flex items-center gap-2">
              <span
                className="h-8 w-8 shrink-0 rounded-md border border-[#272E3D]"
                style={{ backgroundColor: accentHex }}
              />
              <input
                type="text"
                value={hexInput}
                onChange={(e) => {
                  const val = e.target.value;
                  setHexInput(val);
                  const clean = val.trim().startsWith('#') ? val.trim() : `#${val.trim()}`;
                  if (/^#[0-9A-Fa-f]{6}$/.test(clean)) {
                    if (!isAccentContrastSafe(clean)) {
                      const ratio = contrastRatio(clean, COLORS.panel);
                      setHexContrastError(
                        `Too dark (${ratio.toFixed(1)}:1). Choose a brighter accent (at least 4.5:1 contrast).`,
                      );
                    } else {
                      setHexContrastError(null);
                    }
                  } else {
                    setHexContrastError(null);
                  }
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') applyCustomHex();
                }}
                onBlur={applyCustomHex}
                maxLength={7}
                aria-label="Custom accent hex color"
                aria-invalid={Boolean(hexContrastError)}
                className={`h-8 flex-1 rounded-md border bg-[#0E1116] px-2.5 font-mono text-[12.5px] text-ink focus:outline-none ${
                  hexContrastError
                    ? 'border-bad focus:border-bad'
                    : 'border-[#272E3D] focus:border-accent'
                }`}
              />
              <Button
                size="sm"
                variant="secondary"
                disabled={accentHex.toUpperCase() === COLORS.defaultAccent.toUpperCase()}
                onClick={() => {
                  setHexContrastError(null);
                  resetAccent();
                  setHexInput(COLORS.defaultAccent);
                }}
              >
                Default
              </Button>
            </div>
            {hexContrastError && (
              <p role="alert" className="text-[11.5px] font-medium text-warn">
                {hexContrastError}
              </p>
            )}
          </div>

          {/* Local Profile Nicknames & Icons */}
          <div className="flex flex-col gap-2 border-t border-[#1E2430] pt-3.5">
            <div className="flex items-center justify-between gap-2">
              <CapsLabel>Profile Names &amp; Icons</CapsLabel>
              <StatusPill tone="neutral" dot={false}>
                Browser Local
              </StatusPill>
            </div>
            <div className="flex flex-col divide-y divide-[#1E2430]">
              {[0, 1, 2, 3].map((pIdx) => {
                const isCur = isCustom && activeProfile === pIdx;
                const dotColor = PROFILE_DOT_COLORS[pIdx];
                const normalizedIcon = normalizeProfileIcon(localPrefs.profileIcons[pIdx]);
                const isExpanded = expandedIconProfile === pIdx;
                return (
                  <div
                    key={pIdx}
                    className="flex flex-col gap-2 py-2 first:pt-0 last:pb-0"
                  >
                    <div className="flex items-center gap-2">
                      <span
                        className="h-2.5 w-2.5 shrink-0 rounded-full"
                        style={{ backgroundColor: dotColor }}
                      />
                      <span
                        className={`w-6 font-mono text-[12px] font-bold ${
                          isCur ? 'text-accent' : 'text-muted'
                        }`}
                      >
                        P{pIdx + 1}
                      </span>
                      <button
                        type="button"
                        aria-expanded={isExpanded}
                        aria-label={`Choose icon for Profile ${pIdx + 1}`}
                        title={`Change P${pIdx + 1} icon`}
                        onClick={() =>
                          setExpandedIconProfile((cur) => (cur === pIdx ? null : pIdx))
                        }
                        className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-md border transition-colors cursor-pointer ${
                          isExpanded
                            ? 'border-accent bg-accent text-on-accent'
                            : 'border-[#1E2430] bg-[#0E1116] text-ink hover:border-line'
                        }`}
                      >
                        <Icon
                          name={resolveProfileIconGlyph(localPrefs.profileIcons[pIdx])}
                          size={14}
                        />
                      </button>
                      <input
                        type="text"
                        value={localPrefs.profileNicknames[pIdx]}
                        onChange={(e) =>
                          updateProfileMeta(pIdx, { nickname: e.target.value })
                        }
                        maxLength={28}
                        aria-label={`Profile ${pIdx + 1} nickname`}
                        className="h-8 min-w-0 flex-1 rounded-md border border-[#1E2430] bg-[#0E1116] px-2.5 text-[12.5px] font-medium text-ink focus:border-accent focus:outline-none"
                      />
                    </div>
                    {isExpanded && (
                      <div className="flex flex-wrap items-center gap-1.5 pl-10">
                        {PROFILE_ICON_CATALOG.map((opt) => {
                          const on = normalizedIcon === opt.id;
                          return (
                            <button
                              key={opt.id}
                              type="button"
                              title={opt.label}
                              aria-label={`Set Profile ${pIdx + 1} icon to ${opt.label}`}
                              aria-pressed={on}
                              onClick={() => updateProfileMeta(pIdx, { icon: opt.id })}
                              className={`flex h-8 w-8 items-center justify-center rounded-md border transition-colors cursor-pointer ${
                                on
                                  ? 'border-accent bg-accent text-on-accent'
                                  : 'border-[#1E2430] bg-[#0E1116] text-muted hover:border-line hover:text-ink'
                              }`}
                            >
                              <Icon name={opt.icon} size={14} />
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </Card>

        {/* HARDWARE GLOBAL OPTIONS CARD (Onboard Chip via Draft) */}
        <Card className="flex flex-col gap-4">
          <CardTitle
            subtitle="Stored in onboard keyboard flash. Edits flow through your Draft until Save."
            action={
              <StatusPill tone={isCustom ? 'accent' : 'neutral'} dot={false}>
                {isCustom ? 'Draft → Flash' : 'Not Connected'}
              </StatusPill>
            }
          >
            Hardware Global Options
          </CardTitle>

          {!isCustom ? (
            <InfoBox tone="neutral" icon="keyboard">
              Connect a MAD60 HE V2 in LeiifaMLv2 mode (or enter Demo Mode) to adjust USB polling
              rate, Tachyon Mode, LED rail cap, and onboard profiles.
            </InfoBox>
          ) : (
            <>
              {/* Flat Spec Rows matching desktop Tachyon/Keyboard card */}
              <div className="border-t border-[#1E2430] pt-1">
                <SpecRow label="Device" value={deviceName} />
                <SpecRow
                  label="Firmware"
                  value={`LeiifaMLv2 ${draft.versionString}${source === 'demo' ? ' (Demo)' : ''}`}
                  mono
                />
                <SpecRow
                  label="Draft Status"
                  value={isDirty ? `${diff.changeCount} unsaved changes` : 'All synced'}
                  last
                />
              </div>

              {/* USB Polling Rate (1 kHz / 8 kHz) */}
              <div className="flex flex-col gap-2 border-t border-[#1E2430] pt-3.5">
                <div className="flex items-center justify-between gap-2">
                  <CapsLabel>USB Polling Rate</CapsLabel>
                  <StatusPill tone="accent" dot={false}>
                    Draft → Flash
                  </StatusPill>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  {[
                    {
                      high: true,
                      title: '8,000 Hz',
                      desc: '0.125 ms USB High-Speed for lowest latency.',
                    },
                    {
                      high: false,
                      title: '1,000 Hz',
                      desc: '1.0 ms for legacy BIOS & KVM compatibility.',
                    },
                  ].map((opt) => {
                    const selected = draft.options.highPollingRateEnabled === opt.high;
                    return (
                      <button
                        key={opt.title}
                        type="button"
                        disabled={savingDraft}
                        onClick={() => {
                          if (selected) return;
                          mutateDraft((d) => {
                            d.options.highPollingRateEnabled = opt.high;
                          }, `Set USB polling rate to ${opt.high ? '8 kHz' : '1 kHz'}`);
                        }}
                        className={`flex flex-col gap-1 rounded-lg border p-3 text-left transition-colors cursor-pointer ${
                          selected
                            ? 'border-accent bg-[#191E28]'
                            : 'border-[#1E2430] bg-[#0E1116] hover:border-[#272E3D]'
                        }`}
                      >
                        <div className="flex items-center gap-2">
                          <span
                            className={`flex h-4 w-4 items-center justify-center rounded-full border-2 ${
                              selected ? 'border-accent' : 'border-muted'
                            }`}
                          >
                            {selected && <span className="h-2 w-2 rounded-full bg-accent" />}
                          </span>
                          <span className="font-mono text-[13px] font-bold text-ink">
                            {opt.title}
                          </span>
                        </div>
                        <span className="text-[11px] leading-snug text-muted">{opt.desc}</span>
                      </button>
                    );
                  })}
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-[11.5px] text-muted">
                      Reboot to apply polling rate changes without unplugging.
                    </span>
                    <StatusPill tone="warn" dot={false}>
                      Writes Immediately
                    </StatusPill>
                  </div>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={savingDraft || busyHardwareOp}
                    onClick={() => void handleReboot()}
                  >
                    Reboot Keyboard
                  </Button>
                </div>
              </div>

              {/* Real Tachyon Mode & LED Rail Cap (flat rows) */}
              {draft.rgb && (
                <div className="flex flex-col divide-y divide-[#1E2430] border-t border-[#1E2430] pt-1">
                  <div className="flex items-center justify-between gap-3 py-3">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[13px] font-semibold text-ink">
                          Real Tachyon Mode
                        </span>
                        <StatusPill tone="accent" dot={false}>
                          Draft → Flash
                        </StatusPill>
                      </div>
                      <div className="text-[11.5px] text-muted">
                        Keeps Static RGB lit for dark rooms while pausing animations, and activates
                        Hyper-Tachyon priority scanning (12–21 kHz) when enabled in Actuation.
                      </div>
                    </div>
                    <Switch
                      label="Real Tachyon Mode"
                      checked={draft.rgb.tachyonMode}
                      disabled={savingDraft}
                      onChange={() => {
                        const wasTachyon = Boolean(draft.rgb?.tachyonMode);
                        mutateDraft((d) => {
                          if (!d.rgb) return;
                          d.rgb.tachyonMode = !d.rgb.tachyonMode;
                          d.rgb.presetId = 0xff;
                        }, `${wasTachyon ? 'Disabled' : 'Enabled'} Real Tachyon Mode`);
                      }}
                    />
                  </div>

                  <div className="flex items-center justify-between gap-3 pt-3">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[13px] font-semibold text-ink">
                          LED Rail Brightness Cap
                        </span>
                        <StatusPill
                          tone={draft.rgb.brightnessUnlock ? 'warn' : 'ok'}
                          dot={false}
                          className="font-mono"
                        >
                          {draft.rgb.brightnessUnlock ? '100% Unlocked' : '70% Safe Cap'}
                        </StatusPill>
                        <StatusPill tone="accent" dot={false}>
                          Draft → Flash
                        </StatusPill>
                      </div>
                      <div className="mt-0.5 text-[11.5px] text-muted">
                        70% cap protects 5V USB power on hubs & longer cables. Unlock 100% only on a
                        direct high-power port.
                      </div>
                    </div>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={savingDraft}
                      onClick={() => {
                        const wasUnlocked = Boolean(draft.rgb?.brightnessUnlock);
                        mutateDraft((d) => {
                          if (!d.rgb) return;
                          d.rgb.brightnessUnlock = !d.rgb.brightnessUnlock;
                          if (
                            !d.rgb.brightnessUnlock &&
                            d.rgb.brightness > LIBHMK_LIMITS.RGB_SOFT_CAP
                          ) {
                            d.rgb.brightness = LIBHMK_LIMITS.RGB_SOFT_CAP;
                          }
                        }, `Set LED rail cap to ${wasUnlocked ? '70% Safe Cap' : '100% Unlocked'}`);
                      }}
                    >
                      {draft.rgb.brightnessUnlock ? '70% Cap' : 'Unlock 100%'}
                    </Button>
                  </div>
                </div>
              )}

              {/* Onboard Profile Quick-Manage */}
              <div className="flex flex-col gap-2.5 border-t border-[#1E2430] pt-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <CapsLabel>Onboard Profiles (P1–P4)</CapsLabel>
                    <StatusPill tone="warn" dot={false}>
                      Writes Immediately
                    </StatusPill>
                  </div>
                  <span className="font-mono text-[11px] text-accent">
                    Active: P{activeProfile + 1} · {localPrefs.profileNicknames[activeProfile]}
                  </span>
                </div>

                <div className="grid grid-cols-4 gap-1.5">
                  {[0, 1, 2, 3].map((pIdx) => {
                    const active = activeProfile === pIdx;
                    const armed = confirmSwitchProfile === pIdx;
                    return (
                      <button
                        key={pIdx}
                        type="button"
                        disabled={busyHardwareOp || savingDraft}
                        onClick={() => {
                          if (active) return;
                          if (isDirty && !armed) {
                            setConfirmSwitchProfile(pIdx);
                            return;
                          }
                          setConfirmSwitchProfile(null);
                          setBusyHardwareOp(true);
                          void switchProfile(pIdx).finally(() => setBusyHardwareOp(false));
                        }}
                        className={`flex flex-col items-center gap-0.5 rounded-lg border px-2 py-2 transition-colors cursor-pointer ${
                          armed
                            ? 'border-warn-border bg-warn-bg text-warn font-semibold'
                            : active
                            ? 'border-accent bg-[#191E28] text-ink'
                            : 'border-[#1E2430] bg-[#0E1116] text-muted hover:border-[#272E3D] hover:text-ink'
                        }`}
                      >
                        <div className="flex items-center gap-1.5">
                          <span
                            className="h-2 w-2 rounded-full"
                            style={{ backgroundColor: PROFILE_DOT_COLORS[pIdx] }}
                          />
                          <span className="font-mono text-[12px] font-bold">
                            {armed ? `P${pIdx + 1}?` : `P${pIdx + 1}`}
                          </span>
                        </div>
                        <span className="max-w-full truncate text-[10.5px]">
                          {armed
                            ? `Discard & switch to P${pIdx + 1}?`
                            : localPrefs.profileNicknames[pIdx]}
                        </span>
                      </button>
                    );
                  })}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-[11px] text-muted">
                      Duplicate P{activeProfile + 1} →
                    </span>
                    {[0, 1, 2, 3]
                      .filter((dst) => dst !== activeProfile)
                      .map((dst) => {
                        const armed = confirmDuplicateDst === dst;
                        return (
                          <Button
                            key={dst}
                            size="sm"
                            variant={armed ? 'primary' : 'secondary'}
                            disabled={busyHardwareOp || savingDraft}
                            onClick={() => void handleDuplicate(dst)}
                          >
                            {armed ? `Copy → P${dst + 1}?` : `P${dst + 1}`}
                          </Button>
                        );
                      })}
                  </div>

                  <Button
                    size="sm"
                    variant={confirmResetProfile ? 'danger' : 'ghost'}
                    disabled={busyHardwareOp || savingDraft}
                    onClick={() => void handleResetActiveProfile()}
                  >
                    {confirmResetProfile
                      ? `Confirm Reset P${activeProfile + 1}`
                      : `Reset P${activeProfile + 1}`}
                  </Button>
                </div>
              </div>
            </>
          )}
        </Card>
      </div>

      {/* Row 1.5: Live Board Health Telemetry (0xEE, LeiifaMLv2 v2.11+) */}
      <Card className="flex flex-col gap-3.5">
        <CardTitle
          subtitle="Live MCU temperature, 3.3 V power rail, and hardware scan-speed telemetry."
          action={
            isCustom && boardHealth ? (
              <Button
                size="sm"
                variant="secondary"
                disabled={healthBusy || savingDraft || busyHardwareOp}
                onClick={() => void refreshBoardHealth()}
              >
                {healthBusy ? 'Measuring…' : 'Refresh Reading'}
              </Button>
            ) : isCustom ? (
              <StatusPill tone="warn" dot={false}>
                LeiifaMLv2 v2.11+
              </StatusPill>
            ) : (
              <StatusPill tone="neutral" dot={false}>
                Not Connected
              </StatusPill>
            )
          }
        >
          Board Health
        </CardTitle>

        {!isCustom ? (
          <InfoBox tone="neutral" icon="keyboard">
            Connect a MAD60 HE V2 in LeiifaMLv2 v2.11+ mode (or enter Demo Mode) to view live chip
            temperature, 3.3 V power rail health, and measured scan speed.
          </InfoBox>
        ) : !boardHealth ? (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[#1E2430] bg-[#0E1116] px-3.5 py-3">
            <p className="text-[12.5px] leading-relaxed text-body">
              Live temperature &amp; scan-speed telemetry requires{' '}
              <strong className="text-ink">LeiifaMLv2 v2.11</strong> or newer. Update in the
              Firmware tab to enable Board Health sensors and cooler 168 MHz WFI sleep.
            </p>
            <Button
              size="sm"
              variant="primary"
              onClick={() => setActiveTab('firmware')}
            >
              Open Firmware Hub →
            </Button>
          </div>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-2">
              <StatusPill tone={healthTempTier.tone}>
                {healthTempTier.label} · {healthTempC!.toFixed(1)} °C
              </StatusPill>
              <StatusPill tone={healthLowPower ? 'warn' : 'ok'}>
                Power: {healthLowPower ? 'Low Power' : 'Healthy'}
              </StatusPill>
              {boardHealth.ext && (
                <>
                  <StatusPill
                    tone={
                      (boardHealth.ext.fwFeatureFlags & HEALTH_FEAT_FLAGS.SOF_LOCKED_NOW) !== 0
                        ? 'ok'
                        : 'neutral'
                    }
                  >
                    {(boardHealth.ext.fwFeatureFlags & HEALTH_FEAT_FLAGS.SOF_LOCKED_NOW) !== 0
                      ? '8K SOF Locked'
                      : 'SOF Free-Run'}
                  </StatusPill>
                  {(boardHealth.ext.fwFeatureFlags & HEALTH_FEAT_FLAGS.TOURNAMENT_ACTIVE) !== 0 && (
                    <StatusPill tone="ok">Tournament Safe</StatusPill>
                  )}
                </>
              )}
              <span className="text-[12px] text-muted">
                Live sensors inside your keyboard. Safe temperatures stay below 55 °C and steady
                USB power sits near 3.30 V.
              </span>
            </div>

            <div className="border-t border-[#1E2430] pt-1">
              <SpecRow
                label="Chip Temperature"
                value={`${healthTempC!.toFixed(1)} °C (${healthTempTier.label})`}
                mono
              />
              <SpecRow label="Power Rail (3.3 V)" value={healthPowerVal} mono />
              <SpecRow label="Live Scan Speed" value={healthScanVal} mono />
              <SpecRow
                label="Processor Speed"
                value={`${boardHealth.sysclkMhz} MHz · Low-power sleep active`}
                mono
                last={!boardHealth.ext}
              />
              {boardHealth.ext && (() => {
                const ext = boardHealth.ext;
                const sofLocked = (ext.fwFeatureFlags & HEALTH_FEAT_FLAGS.SOF_LOCKED_NOW) !== 0;
                const sofVal = sofLocked
                  ? `Locked · ${ext.scanToUsbUs} µs scan→USB · ±${(ext.sofJitterUsX10 / 10).toFixed(1)} µs jitter`
                  : 'Unlocked (1 kHz or free-running)';
                const railVal = `${(ext.minVddaMv / 1000).toFixed(3)} V min · ${ext.pvmBrownoutCount} PVM trips · ${(ext.vddaScaleQ15 / 32768).toFixed(4)}× gain`;
                const ppmSign = ext.thermalSpanPpm >= 0 ? '+' : '';
                const wearVal = `${ext.wlEraseCount.toLocaleString()} erases · ${ppmSign}${ext.thermalSpanPpm} ppm NdFeB · ${ext.activePrioMuxes}/4 T2 muxes`;
                return (
                  <>
                    <SpecRow label="USB 8K SOF Sync" value={sofVal} mono />
                    <SpecRow label="Rail Floor & PVM Guard" value={railVal} mono />
                    <SpecRow label="Flash Wear & Thermal Comp" value={wearVal} mono last />
                  </>
                );
              })()}
            </div>

            {boardHealth.brownoutActive && (
              <InfoBox tone="warn" icon="warning">
                Your USB port&apos;s voltage dipped slightly, so the keyboard gently dimmed its LEDs
                to keep key presses rock-solid. Plugging directly into a motherboard USB port
                usually resolves this.
              </InfoBox>
            )}

            {boardHealth.ext &&
              boardHealth.ext.minVddaMv > 0 &&
              boardHealth.ext.minVddaMv < 3220 &&
              !boardHealth.brownoutActive && (
                <InfoBox tone="warn" icon="warning">
                  Session minimum 3.3 V rail touched{' '}
                  <strong>{(boardHealth.ext.minVddaMv / 1000).toFixed(3)} V</strong>. Using a
                  direct motherboard USB port keeps analog Hall readings maximally stable.
                </InfoBox>
              )}

            {boardHealth.ext &&
              (boardHealth.ext.fwFeatureFlags & HEALTH_FEAT_FLAGS.MAGNETIC_ANOMALY) !== 0 && (
                <InfoBox tone="warn" icon="warning" title="External magnetic field detected">
                  A strong external magnet (e.g. MagSafe phone, speaker, or desk magnet) shifted
                  resting Hall baselines at boot. Move magnets away and re-plug if needed.
                </InfoBox>
              )}

            {boardHealth.ext &&
              (boardHealth.ext.fwFeatureFlags & HEALTH_FEAT_FLAGS.WL_RAM_FALLBACK) !== 0 && (
                <InfoBox tone="warn" icon="warning" title="Flash write protection active">
                  Settings are temporarily running in RAM-only mode to protect onboard flash.
                </InfoBox>
              )}
          </>
        )}
      </Card>

      {/* Row 2: 4-Profile JSON Backups + Dedicated Firmware Hub Link */}
      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-[minmax(0,1fr)_340px]">
        {/* 4-PROFILE JSON BACKUPS */}
        <Card className="flex flex-col gap-4">
          <CardTitle
            subtitle="Desktop-compatible LibhmkBackup JSON containing all 4 profiles, RGB studio, macros, and local prefs."
            action={
              <Button
                variant="primary"
                size="sm"
                icon="backup"
                disabled={!isCustom || exporting || savingDraft}
                onClick={() => void handleExportBackup()}
              >
                {exporting
                  ? exportStatus ?? 'Exporting…'
                  : 'Export All 4 Profiles (.json)'}
              </Button>
            }
          >
            4-Profile JSON Backups
          </CardTitle>

          {/* Drag-and-Drop Import Dropzone */}
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setDragActive(true);
            }}
            onDragLeave={() => setDragActive(false)}
            onDrop={(e) => {
              e.preventDefault();
              setDragActive(false);
              const file = e.dataTransfer.files?.[0];
              if (file) void handleBackupFile(file);
            }}
            onClick={() => fileInputRef.current?.click()}
            role="button"
            tabIndex={0}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                fileInputRef.current?.click();
              }
            }}
            className={`flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed px-5 py-6 text-center transition-colors cursor-pointer ${
              dragActive
                ? 'border-accent bg-accent/10'
                : 'border-[#272E3D] bg-[#0E1116] hover:border-accent/60 hover:bg-[#191E28]/50'
            }`}
          >
            <input
              ref={fileInputRef}
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) void handleBackupFile(file);
                e.target.value = '';
              }}
            />
            <Icon name="backup" size={20} className="text-accent" />
            <div className="text-[13px] font-semibold text-ink">
              Drop a Custom 4-Profile <code className="font-mono text-accent">.json</code> backup
              here, or click to browse
            </div>
            <p className="text-[12px] text-muted">
              Validated offline against desktop <code className="font-mono">LibhmkBackup</code>{' '}
              schema &amp; protected bootloader key guards. Loads safely into Draft first.
            </p>
          </div>

          {/* Flat Import Preview Section */}
          {importPreview && (
            <div className="flex flex-col gap-3 border-t border-[#1E2430] pt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 min-w-0">
                  <StatusPill tone={importPreview.ok ? 'ok' : 'bad'}>
                    {importPreview.ok ? 'Valid Backup' : 'Validation Failed'}
                  </StatusPill>
                  {importFileName && (
                    <span className="truncate font-mono text-[12px] text-ink">
                      {importFileName}
                    </span>
                  )}
                </div>
                <button
                  type="button"
                  onClick={() => {
                    setImportPreview(null);
                    setImportFileName(null);
                  }}
                  className="text-muted hover:text-ink cursor-pointer"
                  aria-label="Clear backup preview"
                >
                  <Icon name="close" size={14} />
                </button>
              </div>

              {!importPreview.ok ? (
                <ul className="flex flex-col gap-1 text-[12px] text-bad">
                  {importPreview.errors.map((err, i) => (
                    <li key={i}>• {err}</li>
                  ))}
                </ul>
              ) : (
                importPreview.backup && (
                  <>
                    <p className="text-[12.5px] font-medium text-ink">
                      {summarizeLibhmkBackup(importPreview.backup)}
                    </p>

                    <div className="border-t border-[#1E2430] pt-1">
                      <SpecRow
                        label="Backup Firmware"
                        value={formatLibhmkVersion(importPreview.backup.firmware_version)}
                        mono
                      />
                      <SpecRow
                        label="Profiles Included"
                        value={`${importPreview.backup.profiles.length} onboard profiles (P${
                          importPreview.backup.active_profile + 1
                        } active)`}
                      />
                      <SpecRow
                        label="Created At"
                        value={importPreview.backup.created_at || 'Unknown'}
                        mono
                      />
                      <SpecRow
                        label="Local Nicknames"
                        value={
                          importPreview.backup.local_prefs
                            ? importPreview.backup.local_prefs.profileNicknames.join(' · ')
                            : 'Not included (desktop CLI backup)'
                        }
                      />
                      <SpecRow
                        label="Switch Travel Prefs"
                        value={
                          importPreview.backup.local_prefs
                            ? switchTravelSummary(importPreview.backup.local_prefs.switchTravelMm)
                            : 'Keep current browser settings'
                        }
                        last
                      />
                    </div>

                    {importPreview.warnings.length > 0 && (
                      <InfoBox tone="warn" icon="warning">
                        {importPreview.warnings.join(' · ')}
                      </InfoBox>
                    )}

                    {importPreview.backup.local_prefs && (
                      <label className="flex items-center gap-2 text-[12.5px] text-body cursor-pointer">
                        <input
                          type="checkbox"
                          checked={restoreLocalPrefs}
                          onChange={(e) => setRestoreLocalPrefs(e.target.checked)}
                          className="h-4 w-4 accent-[var(--accent)] cursor-pointer"
                        />
                        <span>
                          Also restore browser-local nicknames, switch travel labels, accent &
                          finish
                        </span>
                      </label>
                    )}

                    <div className="flex flex-col gap-2.5 pt-1">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-[11.5px] text-muted">
                          {restoringAllProfiles
                            ? restoreAllStatus ?? 'Restoring all 4 profiles to keyboard…'
                            : 'Load just the active profile into Draft for review, or write all 4 profiles directly to flash.'}
                        </span>
                      </div>
                      <div className="flex flex-wrap items-center justify-end gap-2">
                        <Button
                          variant="secondary"
                          size="sm"
                          icon="check"
                          disabled={!isCustom || savingDraft || restoringAllProfiles}
                          onClick={handleLoadBackupIntoDraft}
                        >
                          Load Active Profile into Draft
                        </Button>
                        <Button
                          variant={confirmRestoreAll ? 'danger' : 'primary'}
                          size="sm"
                          icon="backup"
                          disabled={!isCustom || savingDraft || restoringAllProfiles}
                          onClick={() => void handleRestoreAllFourProfiles()}
                        >
                          {restoringAllProfiles
                            ? restoreAllStatus ?? 'Restoring…'
                            : confirmRestoreAll
                              ? 'Confirm Restore All 4 Profiles?'
                              : 'Restore All 4 Profiles to Keyboard'}
                        </Button>
                      </div>
                    </div>
                  </>
                )
              )}
            </div>
          )}
        </Card>

        {/* QUICK LINK CARD TO TOP-LEVEL FIRMWARE TAB */}
        <Card className="flex flex-col gap-3">
          <CardTitle subtitle="Flashing, Stock HE 1.01 migration, and DuckBread IAP recovery live in the dedicated Firmware tab.">
            Firmware & Recovery Hub
          </CardTitle>

          <div className="border-t border-[#1E2430] pt-1">
            <SpecRow label="Bundled Firmware" value="LeiifaMLv2 v2.14 (168 MHz · MD60 CRC32)" mono />
            <SpecRow label="Factory Bootloader" value="373B:210D (Never erased)" mono />
            <SpecRow label="Stock Revert" value="Official CDN + Local Verify" last />
          </div>

          <p className="text-[12px] leading-relaxed text-muted">
            Switch between LeiifaMLv2 v2.14 and verified Stock HE 1.01, save your Stock backup, or
            recover from Bootloader Mode cleanly.
          </p>

          <Button
            variant="primary"
            icon="warning"
            className="w-full"
            onClick={() => setActiveTab('firmware')}
          >
            Open Firmware Hub →
          </Button>
        </Card>
      </div>
    </div>
  );
}

export default SettingsBackupView;
