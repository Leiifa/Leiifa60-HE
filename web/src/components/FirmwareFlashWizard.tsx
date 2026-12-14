import { useEffect, useRef, useState } from 'react';
import {
  checkBatteryForFlash,
  type BatteryCheckResult,
  type ConnectableMode,
  type DeviceMode,
} from '@/hid';
import type {
  IapFlashProgress,
  IapFlashResult,
  IapVerifyResult,
  VerifyFirmwareOptions,
} from '@/iap';
import { Icon } from './Icon';
import {
  Button,
  CapsLabel,
  InfoBox,
  Modal,
  SpecRow,
  StatusPill,
} from './ui';

export interface FlashWizardJob {
  targetKind: 'custom' | 'stock';
  title: string;
  subtitle: string;
  bytes: Uint8Array;
  verifyResult: IapVerifyResult;
  verifyOptions: VerifyFirmwareOptions;
}

export interface FirmwareFlashWizardProps {
  open: boolean;
  job: FlashWizardJob | null;
  currentMode: DeviceMode;
  isDemo: boolean;
  onClose: () => void;
  onRebootToBootloader: () => Promise<void>;
  onSelectBootloaderDevice: () => Promise<ConnectableMode | null>;
  onExecuteFlash: (
    bytes: Uint8Array,
    verifyOptions: VerifyFirmwareOptions,
    onProgress: (p: IapFlashProgress) => void,
  ) => Promise<IapFlashResult>;
  onReconnectTarget: (target: ConnectableMode) => Promise<ConnectableMode | null>;
  onFlashBusyChange: (busy: boolean) => void;
}

type WizardStep = 'reboot' | 'pick_bootloader' | 'flashing' | 'complete' | 'error';

function formatFlashStage(stage: IapFlashProgress['stage'] | undefined): string {
  switch (stage) {
    case 'verify':
      return 'Verifying firmware image';
    case 'preflight':
      return 'Preparing flash session';
    case 'settle':
      return 'Waiting for recovery bootloader';
    case 'init':
      return 'Handshaking with bootloader';
    case 'erase':
      return 'Erasing app memory';
    case 'write':
      return 'Writing verified firmware chunks';
    case 'reboot':
      return 'Rebooting keyboard';
    case 'done':
      return 'Flash complete';
    default:
      return 'Preparing flash sequence…';
  }
}

export function FirmwareFlashWizard({
  open,
  job,
  currentMode,
  isDemo,
  onClose,
  onRebootToBootloader,
  onSelectBootloaderDevice,
  onExecuteFlash,
  onReconnectTarget,
  onFlashBusyChange,
}: FirmwareFlashWizardProps) {
  const [step, setStep] = useState<WizardStep>('reboot');
  const [initialMode, setInitialMode] = useState<DeviceMode>(currentMode);
  const [rebootedToBootloader, setRebootedToBootloader] = useState(false);
  const [battery, setBattery] = useState<BatteryCheckResult | null>(null);
  const [busyAction, setBusyAction] = useState(false);
  const [progress, setProgress] = useState<IapFlashProgress | null>(null);
  const [flashResult, setFlashResult] = useState<IapFlashResult | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const currentModeRef = useRef<DeviceMode>(currentMode);
  currentModeRef.current = currentMode;

  // Initialize wizard state strictly when opened with a new job (never on currentMode transitions mid-flash)
  useEffect(() => {
    if (!open || !job) return;
    const modeAtOpen = currentModeRef.current;
    setInitialMode(modeAtOpen);
    setRebootedToBootloader(modeAtOpen === 'bootloader');
    setErrorMsg(null);
    setProgress(null);
    setFlashResult(null);
    setBusyAction(false);
    setStep(modeAtOpen === 'bootloader' ? 'pick_bootloader' : 'reboot');

    let cancelled = false;
    checkBatteryForFlash().then((res) => {
      if (!cancelled) setBattery(res);
    });
    return () => {
      cancelled = true;
    };
  }, [open, job]);

  // Keep flashInProgress synchronized during active steps
  useEffect(() => {
    const active =
      open && (step === 'flashing' || step === 'pick_bootloader' || busyAction);
    onFlashBusyChange(active);
    return () => onFlashBusyChange(false);
  }, [open, step, busyAction, onFlashBusyChange]);

  if (!open || !job) return null;

  const isFlashingNow = step === 'flashing';
  const targetMode: ConnectableMode = job.targetKind === 'custom' ? 'custom' : 'stock';
  const targetDisplayName =
    job.targetKind === 'custom' ? 'LeiifaMLv2' : 'Stock HE 1.01';
  const targetUsbId =
    job.targetKind === 'custom' ? '373B:1123' : '373B:1122';
  const rebootCommandLabel =
    initialMode === 'stock'
      ? '96 96 96 98 (Stock → Bootloader)'
      : '0x02 (LeiifaMLv2 → Bootloader)';

  const handleStep1Reboot = async () => {
    setBusyAction(true);
    setErrorMsg(null);
    try {
      await onRebootToBootloader();
      setRebootedToBootloader(true);
      setStep('pick_bootloader');
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
      setStep('error');
    } finally {
      setBusyAction(false);
    }
  };

  const handleSelectBootloaderAndFlash = async () => {
    if (battery && !battery.ok) {
      setErrorMsg(battery.message);
      setStep('error');
      return;
    }

    setBusyAction(true);
    setErrorMsg(null);

    try {
      // In real WebHID mode, if not already connected to 373B:210D, open the picker
      if (!isDemo && currentModeRef.current !== 'bootloader') {
        const connected = await onSelectBootloaderDevice();
        if (connected !== 'bootloader') {
          setBusyAction(false);
          return;
        }
      }

      setStep('flashing');
      const res = await onExecuteFlash(job.bytes, job.verifyOptions, (p) => {
        setProgress(p);
      });
      setFlashResult(res);
      setStep('complete');
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
      setStep('error');
    } finally {
      setBusyAction(false);
    }
  };

  const handleConnectAfterFlash = async () => {
    setBusyAction(true);
    try {
      await onReconnectTarget(targetMode);
      onClose();
    } finally {
      setBusyAction(false);
    }
  };

  const stepIndex =
    step === 'reboot'
      ? 1
      : step === 'pick_bootloader'
      ? 2
      : step === 'flashing'
      ? 2
      : step === 'complete'
      ? 3
      : 2;

  return (
    <Modal
      open={open}
      onClose={onClose}
      closable={!isFlashingNow}
      title={job.title}
      maxWidthClass="max-w-[640px]"
    >
      <div className="flex flex-col gap-4">
        <p className="text-[12.5px] text-body leading-relaxed">{job.subtitle}</p>

        {/* 3-Step Visual Stepper */}
        <div className="grid grid-cols-3 gap-2">
          {[
            { num: 1, title: 'Enter Bootloader', desc: 'Recovery mode' },
            { num: 2, title: 'Install Firmware', desc: 'Verify & write' },
            {
              num: 3,
              title: `Connect ${job.targetKind === 'custom' ? 'LeiifaMLv2' : 'Stock'}`,
              desc: targetDisplayName,
            },
          ].map((s) => {
            const done = stepIndex > s.num || step === 'complete';
            const active = stepIndex === s.num && step !== 'complete';
            return (
              <div
                key={s.num}
                className={`rounded-lg border px-3 py-2 ${
                  active
                    ? 'border-accent bg-panel-hi'
                    : done
                    ? 'border-ok-border bg-ok-bg/40'
                    : 'border-line-subtle bg-field'
                }`}
              >
                <div className="flex items-center gap-1.5">
                  <span
                    className={`flex h-5 w-5 items-center justify-center rounded-full font-mono text-[11px] font-bold ${
                      done
                        ? 'bg-ok text-[#0D0F13]'
                        : active
                        ? 'bg-accent text-on-accent'
                        : 'bg-panel-hi text-muted'
                    }`}
                  >
                    {done ? '✓' : s.num}
                  </span>
                  <span className="text-[12px] font-semibold text-ink truncate">
                    {s.title}
                  </span>
                </div>
                <div className="mt-1 pl-6.5 text-[10.5px] text-muted">
                  {s.desc}
                </div>
              </div>
            );
          })}
        </div>

        {/* Browser & Power Safety Guard Badges */}
        <div className="rounded-lg border border-line-subtle bg-field p-3">
          <CapsLabel className="mb-2">Active Safety Guards</CapsLabel>
          <div className="flex flex-wrap items-center gap-2">
            <StatusPill
              tone={isFlashingNow ? 'ok' : 'accent'}
              title="Automatically re-acquired on visibilitychange while flashing"
            >
              Wake Lock {isFlashingNow ? 'Locked' : 'Armed'}
            </StatusPill>
            <StatusPill
              tone={
                !battery
                  ? 'neutral'
                  : battery.ok
                  ? 'ok'
                  : 'bad'
              }
              title={battery?.message ?? 'Checking battery state'}
            >
              {!battery
                ? 'Battery: Checking…'
                : battery.status === 'battery_low'
                ? `Battery Low (${Math.round((battery.level ?? 0) * 100)}%)`
                : battery.status === 'unknown'
                ? 'Power: AC / Desktop OK'
                : `Power: ${
                    battery.charging ? 'Charging' : `${Math.round((battery.level ?? 1) * 100)}%`
                  } OK`}
            </StatusPill>
            <StatusPill
              tone={isFlashingNow ? 'warn' : 'neutral'}
              title="Prevents accidental tab close or reload during firmware write"
            >
              Tab Close Lock {isFlashingNow ? 'Active' : 'Ready'}
            </StatusPill>
            <StatusPill tone="neutral" dot={false}>
              Exclusive HID Guard
            </StatusPill>
          </div>
          {battery && !battery.ok && (
            <div className="mt-2 text-[12px] text-bad font-medium">
              {battery.message}
            </div>
          )}
        </div>

        {/* Verified Firmware Summary */}
        <div className="rounded-lg border border-ok-border bg-ok-bg/30 p-3">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-[12.5px] font-semibold text-ok">
              <Icon name="check" size={14} />
              Firmware Image Verified Locally
            </span>
            <span className="font-mono text-[11px] text-body">
              {job.verifyResult.info.pageCount} pages ·{' '}
              {job.verifyResult.info.size.toLocaleString()} B
            </span>
          </div>
          <p className="mt-1 text-[12px] leading-relaxed text-body">
            Integrity, checksum, and compatibility checks passed. Factory recovery bootloader stays
            protected.
          </p>
        </div>

        {/* Dynamic Step Content */}
        {step === 'reboot' && (
          <InfoBox tone="warn" icon="warning" title="Step 1: Enter Recovery Bootloader">
            Click below to reboot your keyboard into its factory recovery bootloader. It will
            briefly disconnect before appearing in your browser device picker. Make sure{' '}
            <code className="font-mono text-ink">leiifa60-he.exe</code>,{' '}
            <code className="font-mono text-ink">madctl</code>, and{' '}
            <code className="font-mono text-ink">hub.f.gg</code> are closed.
          </InfoBox>
        )}

        {step === 'pick_bootloader' && (
          <InfoBox
            tone="neutral"
            icon="keyboard"
            title={
              currentMode === 'bootloader'
                ? 'Recovery Bootloader Ready'
                : 'Step 2: Select Recovery Bootloader in Browser Picker'
            }
          >
            {currentMode === 'bootloader'
              ? 'Your keyboard is already open in recovery bootloader mode. Click Start Verified Flash to begin.'
              : 'Your keyboard has rebooted into recovery bootloader mode. Because WebHID requires a click for each new USB mode, click below and pick the Bootloader device to begin flashing.'}
          </InfoBox>
        )}

        {step === 'flashing' && (
          <div className="flex flex-col gap-2.5 rounded-lg border border-accent/50 bg-field p-4">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[13px] font-semibold text-ink">
                {formatFlashStage(progress?.stage)}
              </span>
              <span className="font-mono text-[13px] font-bold text-accent tabular-nums">
                {progress?.percent ?? 0}%
              </span>
            </div>
            <div className="h-2.5 w-full rounded-full bg-track overflow-hidden">
              <div
                className="h-full bg-accent transition-[width] duration-150"
                style={{ width: `${progress?.percent ?? 5}%` }}
              />
            </div>
            <div className="flex items-center justify-between text-[11.5px] text-muted">
              <span>
                {progress?.stage === 'erase'
                  ? 'Erasing app memory'
                  : progress?.stage === 'write'
                  ? 'Writing verified firmware chunks'
                  : progress?.stage === 'reboot' || progress?.stage === 'done'
                  ? 'Rebooting keyboard'
                  : 'Preparing flash'}
              </span>
              <span className="font-mono">
                {progress && progress.totalChunks > 0
                  ? `Chunk ${progress.currentChunk} / ${progress.totalChunks}`
                  : 'Keep USB-C cable plugged in. Do not close this tab.'}
              </span>
            </div>
          </div>
        )}

        {step === 'complete' && (
          <InfoBox
            tone="ok"
            icon="check"
            title="Firmware Flashed & Verified!"
          >
            Flashed{' '}
            <strong className="text-ink">
              {flashResult?.pagesFlashed ?? job.verifyResult.info.pageCount} pages (
              {flashResult?.chunksWritten ?? 0} verified chunks)
            </strong>{' '}
            and rebooted your keyboard. Click below to connect to{' '}
            <strong className="text-ink">{targetDisplayName}</strong>.
          </InfoBox>
        )}

        {step === 'error' && (
          <InfoBox tone="bad" icon="warning" title="Flash Sequence Stopped">
            <div>{errorMsg ?? 'An unexpected error occurred.'}</div>
            <div className="mt-1.5 text-[11.5px] text-body">
              Your factory recovery bootloader stays protected and untouched. You can safely retry
              or reconnect in Bootloader mode.
            </div>
          </InfoBox>
        )}

        {/* Collapsible Technical Flash Details */}
        <details className="rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px]">
          <summary className="cursor-pointer select-none font-medium text-muted hover:text-ink">
            Technical flash details
          </summary>
          <div className="mt-2 flex flex-col border-t border-line-subtle pt-1">
            <SpecRow label="SHA-256" value={job.verifyResult.info.sha256} mono />
            <SpecRow
              label="Load Base / Bootloader"
              value={`0x${job.verifyResult.info.loadAddress
                .toString(16)
                .toUpperCase()
                .padStart(8, '0')} (32 KB Factory Bootloader Protected)`}
              mono
            />
            <SpecRow
              label="Vector Table (MSP / Reset)"
              value={`0x${job.verifyResult.info.msp
                .toString(16)
                .toUpperCase()
                .padStart(8, '0')} / 0x${job.verifyResult.info.resetVector
                .toString(16)
                .toUpperCase()
                .padStart(8, '0')}`}
              mono
            />
            {job.verifyResult.info.page0Crc32 !== null && (
              <SpecRow
                label="Page-0 MD60 CRC32"
                value={`0x${job.verifyResult.info.page0Crc32
                  .toString(16)
                  .toUpperCase()
                  .padStart(8, '0')} · Verified`}
                mono
              />
            )}
            <SpecRow label="Reboot Opcode" value={rebootCommandLabel} mono />
            <SpecRow
              label="USB Endpoints"
              value={`Bootloader 373B:210D → Target ${targetUsbId}`}
              mono
            />
            <SpecRow
              label="IAP Transport"
              value="54 B AA 03 chunks · OR-check ACK · AA 96 reboot"
              mono
              last={!progress}
            />
            {progress && (
              <SpecRow
                label="Live Diagnostic"
                value={`${progress.stage}: ${progress.message}`}
                mono
                last
              />
            )}
          </div>
        </details>

        {/* Footer Controls */}
        <div className="flex items-center justify-end gap-2.5 border-t border-line-subtle pt-3">
          {!isFlashingNow && (
            <Button variant="ghost" onClick={onClose}>
              {step === 'complete' ? 'Close' : 'Cancel'}
            </Button>
          )}

          {step === 'reboot' && (
            <Button
              variant="primary"
              icon="quick"
              disabled={busyAction || Boolean(battery && !battery.ok)}
              onClick={handleStep1Reboot}
            >
              {busyAction
                ? 'Rebooting to Bootloader…'
                : 'Step 1: Reboot to Bootloader'}
            </Button>
          )}

          {step === 'pick_bootloader' && (
            <Button
              variant="primary"
              icon="keyboard"
              disabled={busyAction || Boolean(battery && !battery.ok)}
              onClick={handleSelectBootloaderAndFlash}
            >
              {busyAction
                ? 'Opening Bootloader…'
                : currentMode === 'bootloader'
                ? 'Start Verified Flash'
                : 'Select Bootloader & Flash'}
            </Button>
          )}

          {step === 'complete' && (
            <Button
              variant="primary"
              icon="keyboard"
              disabled={busyAction}
              onClick={handleConnectAfterFlash}
            >
              {busyAction ? 'Connecting…' : `Connect ${targetDisplayName}`}
            </Button>
          )}

          {step === 'error' && (
            <Button
              variant="secondary"
              onClick={() => {
                setErrorMsg(null);
                setStep(
                  currentMode === 'bootloader' || rebootedToBootloader
                    ? 'pick_bootloader'
                    : 'reboot',
                );
              }}
            >
              Retry
            </Button>
          )}
        </div>
      </div>
    </Modal>
  );
}
