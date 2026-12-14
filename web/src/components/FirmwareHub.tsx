import { useRef, useState } from 'react';
import { detectCustomReleaseVersion } from '@/hid';
import { verifyFirmwareImage, type IapVerifyResult } from '@/iap';
import type { StockProgress } from '@/stock';
import { useStudio, type VerifiedLocalBin } from '@/state/studioStore';
import { Icon } from './Icon';
import {
  Button,
  InfoBox,
  Modal,
  SpecRow,
  StatusPill,
} from './ui';
import { StockImportDropbox } from './StockImportDropbox';
import {
  FirmwareFlashWizard,
  type FlashWizardJob,
} from './FirmwareFlashWizard';

function hex32(v: number): string {
  return `0x${(v >>> 0).toString(16).toUpperCase().padStart(8, '0')}`;
}

function StockBinVerifierDropzone({
  officialDownloadUrl,
  expectedSha256,
  expectedSha256Prefix,
  verifiedBin,
  onVerified,
  title = 'Verify Downloaded Stock HE 1.01 .bin',
  compact = false,
}: {
  officialDownloadUrl: string;
  expectedSha256?: string;
  expectedSha256Prefix: string;
  verifiedBin: VerifiedLocalBin | null;
  onVerified: (bin: VerifiedLocalBin | null) => void;
  title?: string;
  compact?: boolean;
}) {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const [checking, setChecking] = useState(false);
  const [lastErrorResult, setLastErrorResult] = useState<{
    fileName: string;
    result: IapVerifyResult;
  } | null>(null);

  const handleFile = async (file: File) => {
    setChecking(true);
    setLastErrorResult(null);
    try {
      const buf = await file.arrayBuffer();
      const bytes = new Uint8Array(buf);
      const res = await verifyFirmwareImage(bytes, {
        expectedKind: 'stock',
        expectedSha256,
        expectedSha256Prefix,
      });
      if (res.ok) {
        onVerified({ fileName: file.name, bytes, result: res });
      } else {
        onVerified(null);
        setLastErrorResult({ fileName: file.name, result: res });
      }
    } finally {
      setChecking(false);
    }
  };

  const activeResult = verifiedBin?.result ?? lastErrorResult?.result ?? null;
  const activeName = verifiedBin?.fileName ?? lastErrorResult?.fileName ?? null;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <span className="text-[13.5px] font-semibold text-ink">{title}</span>
        <a
          href={officialDownloadUrl}
          target="_blank"
          rel="noreferrer"
          className="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-accent hover:underline"
        >
          <span>Download official Stock HE 1.01 .bin (cdn.atk.pro) ↗</span>
        </a>
      </div>

      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragging(false);
          const f = e.dataTransfer.files?.[0];
          if (f) void handleFile(f);
        }}
        onClick={() => inputRef.current?.click()}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            inputRef.current?.click();
          }
        }}
        className={`flex flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed px-4 ${
          compact ? 'py-4' : 'py-5'
        } text-center transition-colors cursor-pointer ${
          dragging
            ? 'border-accent bg-[#181D27]'
            : verifiedBin
            ? 'border-ok-border bg-ok-bg/30 hover:border-ok'
            : lastErrorResult
            ? 'border-bad-border bg-bad-bg/30'
            : 'border-[#283040] bg-[#10141C] hover:border-[#3B465E]'
        }`}
      >
        <input
          ref={inputRef}
          type="file"
          accept=".bin,application/octet-stream"
          className="hidden"
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) void handleFile(f);
            e.target.value = '';
          }}
        />
        <Icon
          name={verifiedBin ? 'check' : lastErrorResult ? 'warning' : 'backup'}
          size={19}
          className={
            verifiedBin ? 'text-ok' : lastErrorResult ? 'text-bad' : 'text-accent'
          }
        />
        <div className="text-[13px] font-medium text-ink">
          {checking
            ? 'Running client-side SHA-256, header checksum & vector table checks…'
            : verifiedBin
            ? `Verified Stock .bin: ${verifiedBin.fileName}`
            : 'Drop your downloaded Stock HE 1.01 .bin here to verify locally'}
        </div>
        <div className="text-[12px] text-muted">
          Checked 100% locally in your browser. Official Stock binaries are never redistributed.
        </div>
      </div>

      {/* Verification Inspection Report (flat hairline ledger) */}
      {activeResult && (
        <div
          className={`border-t pt-3 text-[12px] ${
            activeResult.ok ? 'border-ok-border' : 'border-bad-border'
          }`}
        >
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <span
              className={`flex items-center gap-1.5 font-semibold ${
                activeResult.ok ? 'text-ok' : 'text-bad'
              }`}
            >
              <Icon name={activeResult.ok ? 'check' : 'warning'} size={14} />
              {activeResult.ok
                ? `PASSED: Verified Stock HE ${activeResult.info.versionTag}`
                : `FAILED: Rejected ${activeName ?? 'image'}`}
            </span>
            <span className="font-mono text-[11px] text-muted">
              {activeResult.info.size.toLocaleString()} B · {activeResult.info.pageCount} pages
            </span>
          </div>

          {activeResult.errors.length > 0 && (
            <ul className="mb-2 list-disc pl-4 space-y-0.5 text-bad">
              {activeResult.errors.map((err, i) => (
                <li key={i}>{err}</li>
              ))}
            </ul>
          )}

          {activeResult.warnings.length > 0 && (
            <ul className="mb-2 list-disc pl-4 space-y-0.5 text-warn">
              {activeResult.warnings.map((w, i) => (
                <li key={i}>{w}</li>
              ))}
            </ul>
          )}

          <details className="rounded-lg border border-line-subtle bg-field px-3 py-2">
            <summary className="cursor-pointer select-none font-medium text-muted hover:text-ink">
              Technical verification details
            </summary>
            <div className="mt-2 flex flex-col border-t border-line-subtle pt-1">
              <SpecRow label="SHA-256" value={activeResult.info.sha256} mono />
              <SpecRow
                label="Header VID:PID"
                value={`Normal ${activeResult.info.normalVidPid} · Boot ${activeResult.info.bootVidPid}`}
                mono
              />
              <SpecRow
                label="Checksum (0x55555555 - sum)"
                value={`${hex32(activeResult.info.checksum)} (expected ${hex32(
                  activeResult.info.expectedChecksum,
                )})`}
                mono
              />
              <SpecRow label="Load Base" value={hex32(activeResult.info.loadAddress)} mono />
              <SpecRow
                label="Vector Table (MSP / Reset)"
                value={`${hex32(activeResult.info.msp)} / ${hex32(
                  activeResult.info.resetVector,
                )}`}
                mono
                last
              />
            </div>
          </details>
        </div>
      )}
    </div>
  );
}

export function FirmwareHub() {
  const {
    manifest,
    source,
    mode,
    customStatus,
    stockBackupSaved,
    stockBackupTimestamp,
    verifiedStockBin,
    setVerifiedStockBin,
    setFlashInProgress,
    setUdevModalOpen,
    connectWebHid,
    switchDemoMode,
    fetchBundledCustomFirmware,
    downloadStockBackup,
    rebootCurrentDeviceToBootloader,
    executeIapFlash,
    runStockImport,
    runStockFactoryReset,
    addToast,
  } = useStudio();

  const isDemo = source === 'demo';
  const [backupProgress, setBackupProgress] = useState<StockProgress | null>(null);
  const [backingUp, setBackingUp] = useState(false);
  const [overwriteAck, setOverwriteAck] = useState(false);
  const [loadingCustomBin, setLoadingCustomBin] = useState(false);
  const [wizardJob, setWizardJob] = useState<FlashWizardJob | null>(null);
  const [resetModalOpen, setResetModalOpen] = useState(false);
  const [resettingFactory, setResettingFactory] = useState(false);

  const handleBackupStock = async () => {
    setBackingUp(true);
    setBackupProgress(null);
    try {
      await downloadStockBackup((p) => setBackupProgress(p));
    } finally {
      setBackingUp(false);
    }
  };

  const handleOpenCustomFlashWizard = async (title: string, subtitle: string) => {
    setLoadingCustomBin(true);
    try {
      const { bytes, verifyResult } = await fetchBundledCustomFirmware();
      setWizardJob({
        targetKind: 'custom',
        title,
        subtitle,
        bytes,
        verifyResult,
        verifyOptions: {
          expectedKind: 'custom',
          expectedSha256: manifest.custom.sha256,
        },
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addToast('bad', 'Firmware verification failed', msg);
    } finally {
      setLoadingCustomBin(false);
    }
  };

  const handleOpenStockFlashWizard = (title: string, subtitle: string) => {
    if (!verifiedStockBin || !verifiedStockBin.result.ok) {
      addToast(
        'warn',
        'Verified Stock .bin required',
        'Download the official Stock HE 1.01 .bin and drop it into the verifier first.',
      );
      return;
    }
    setWizardJob({
      targetKind: 'stock',
      title,
      subtitle,
      bytes: verifiedStockBin.bytes,
      verifyResult: verifiedStockBin.result,
      verifyOptions: {
        expectedKind: 'stock',
        expectedSha256: manifest.stock.expectedSha256,
        expectedSha256Prefix: manifest.stock.expectedSha256Prefix,
      },
    });
  };

  const handleConfirmFactoryReset = async () => {
    setResettingFactory(true);
    try {
      await runStockFactoryReset();
      setResetModalOpen(false);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addToast('bad', 'Factory reset failed', msg);
    } finally {
      setResettingFactory(false);
    }
  };

  const handleReconnectAfterFlash = async (target: 'custom' | 'stock' | 'bootloader') => {
    if (isDemo) {
      switchDemoMode(target);
      return target;
    }
    return connectWebHid(target);
  };

  const customRelease = customStatus
    ? detectCustomReleaseVersion(customStatus)
    : null;
  const isCustomLatest = Boolean(
    customRelease?.isLatest ||
      customStatus?.versionString.toLowerCase() ===
        manifest.custom.version.toLowerCase(),
  );

  return (
    <div className="flex flex-col gap-8 w-full">
      {/* Unboxed Firmware Hub Header — clean typography + inline status */}
      <div className="flex flex-wrap items-end justify-between gap-4 border-b border-[#1E232E] pb-5">
        <div className="max-w-[70ch]">
          <div className="flex flex-wrap items-center gap-3">
            <h2 className="font-display text-[22px] font-bold tracking-[-0.02em] text-ink">
              Firmware Hub
            </h2>
            {mode === 'stock' && (
              <StatusPill tone="warn">Stock HE 1.01 · Upgrade Ready</StatusPill>
            )}
            {mode === 'bootloader' && (
              <StatusPill tone="warn">Recovery Bootloader · Ready</StatusPill>
            )}
            {mode === 'custom' && (
              <StatusPill tone={isCustomLatest ? 'ok' : 'warn'}>
                Custom {customStatus?.versionString ?? manifest.custom.version} ·{' '}
                {isCustomLatest ? 'Latest' : 'Update Available'}
              </StatusPill>
            )}
          </div>
          <p className="mt-1.5 text-[13.5px] leading-relaxed text-muted">
            Every firmware file is checked locally for integrity and hardware compatibility before
            writing. Factory recovery bootloader stays protected and untouched.
          </p>
        </div>

        <div className="flex items-center gap-4 text-[12px] text-muted">
          <span>Target: Custom {manifest.custom.version}</span>
          <button
            type="button"
            onClick={() => setUdevModalOpen(true)}
            className="text-body hover:text-accent transition-colors cursor-pointer"
          >
            Linux udev
          </button>
        </div>
      </div>

      {/* ==================================================================== */}
      {/* MODE 1: LEAN STOCK MODE (373B:1122) — 4 CLEAN FLAT SECTIONS          */}
      {/* ==================================================================== */}
      {mode === 'stock' && (
        <div className="flex flex-col gap-9">
          {/* Section 1: Mandatory Safety Backup */}
          <section className="flex flex-col gap-5">
            <div className="flex flex-wrap items-baseline justify-between gap-3">
              <div>
                <h2 className="font-display text-[16px] font-semibold text-ink">
                  Mandatory Safety Backup
                </h2>
                <p className="mt-0.5 text-[13px] text-muted">
                  Save your live Stock keyboard settings and verify your official Stock HE 1.01
                  recovery image before flashing LeiifaMLv2.
                </p>
              </div>
              {stockBackupSaved ? (
                <StatusPill tone="ok">
                  Backup saved{stockBackupTimestamp ? ` (${stockBackupTimestamp})` : ''}
                </StatusPill>
              ) : (
                <span className="font-mono text-[11.5px] text-warn">
                  Recommended before flashing
                </span>
              )}
            </div>

            {/* Part (a) Live Stock JSON Backup — flat row, no nested box */}
            <div className="flex flex-col gap-3 rounded-xl border border-[#1E2430] bg-[#12161E] p-5">
              <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="max-w-[62ch]">
                  <div className="text-[13.5px] font-semibold text-ink">
                    Backup Current Stock Config (<code className="font-mono">stock-default.json</code>)
                  </div>
                  <p className="mt-0.5 text-[12.5px] text-muted">
                    Reads actuation, Rapid Trigger, deadzone, switch types, backlight, and keymap
                    over WebHID into a desktop-compatible JSON file.
                  </p>
                </div>
                <Button
                  variant={stockBackupSaved ? 'secondary' : 'primary'}
                  icon={stockBackupSaved ? 'check' : 'backup'}
                  disabled={backingUp}
                  onClick={handleBackupStock}
                >
                  {backingUp
                    ? 'Reading Stock EEPROM…'
                    : stockBackupSaved
                    ? 'Download stock-default.json Again'
                    : 'Backup Current Stock Config'}
                </Button>
              </div>

              {backupProgress && (
                <div className="flex flex-col gap-1.5 pt-2 border-t border-[#1A1F2A]">
                  <div className="flex items-center justify-between text-[12px]">
                    <span className="text-body">{backupProgress.step}</span>
                    <span className="font-mono text-accent">{backupProgress.percent}%</span>
                  </div>
                  <div className="h-1.5 w-full rounded-full bg-[#222834] overflow-hidden">
                    <div
                      className="h-full bg-accent transition-[width] duration-150"
                      style={{ width: `${backupProgress.percent}%` }}
                    />
                  </div>
                </div>
              )}

              {/* Part (b) separated by clean 1px hairline — ZERO nested card! */}
              <div className="border-t border-[#1E2430] pt-4">
                <StockBinVerifierDropzone
                  title="Verify Official Stock HE 1.01 .bin (Local Recovery Check)"
                  officialDownloadUrl={manifest.stock.officialDownloadUrl}
                  expectedSha256={manifest.stock.expectedSha256}
                  expectedSha256Prefix={manifest.stock.expectedSha256Prefix}
                  verifiedBin={verifiedStockBin}
                  onVerified={setVerifiedStockBin}
                />
              </div>
            </div>
          </section>

          {/* Section 2: Upgrade to LeiifaMLv2 */}
          <section className="flex flex-col gap-4 border-t border-[#1E232E] pt-8">
            <div className="flex flex-wrap items-baseline justify-between gap-3">
              <div>
                <h2 className="font-display text-[16px] font-semibold text-ink">
                  Upgrade to LeiifaMLv2 {manifest.custom.version}
                </h2>
                <p className="mt-0.5 max-w-[70ch] text-[13px] text-muted">
                  {manifest.custom.releaseNotes}
                </p>
              </div>
              <span className="font-mono text-[12px] text-accent">
                {manifest.custom.pages} pages · {manifest.custom.size.toLocaleString()} B
              </span>
            </div>

            <div className="rounded-xl border border-accent/40 bg-[#141821] p-5 flex flex-col gap-4">
              {/* Clean horizontal spec strip separated by hairlines (NO 3 nested mini-cards) */}
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-3 border-b border-[#1E2430] pb-4 text-[12.5px]">
                <div>
                  <div className="text-[11px] text-muted">Pinned Release</div>
                  <div className="mt-0.5 font-mono font-semibold text-ink">
                    LeiifaMLv2 {manifest.custom.version} ({manifest.custom.size.toLocaleString()} B)
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-muted">Performance</div>
                  <div className="mt-0.5 font-medium text-ink">
                    ~4.0 kHz Hall (4,044 Hz) · 8 kHz USB HS
                  </div>
                </div>
                <div className="min-w-0">
                  <div className="text-[11px] text-muted">Pre-Flight Safety</div>
                  <div className="mt-0.5 font-medium text-ok">
                    SHA-256 &amp; Bootloader Verified
                  </div>
                </div>
              </div>

              {/* Explicit Overwrite Stock Warning */}
              <InfoBox
                tone="warn"
                icon="warning"
                title="Overwrite Stock Firmware Warning"
              >
                Flashing LeiifaMLv2 <code className="font-mono text-ink">{manifest.custom.version}</code>{' '}
                replaces the Stock HE 1.01 firmware and clears Stock settings. Your factory recovery
                bootloader stays protected so you can flash back to your verified Stock HE 1.01{' '}
                <code className="font-mono">.bin</code> and restore{' '}
                <code className="font-mono">stock-default.json</code> anytime.
              </InfoBox>

              {/* Collapsible Technical Details */}
              <details className="rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px]">
                <summary className="cursor-pointer select-none font-medium text-muted hover:text-ink">
                  Technical verification details
                </summary>
                <div className="mt-2 flex flex-col border-t border-line-subtle pt-1">
                  <SpecRow label="Pinned SHA-256" value={manifest.custom.sha256} mono />
                  <SpecRow label="App Load Base" value="0x08010000 (Bootloader 0x08000000–0x08007FFF protected)" mono />
                  <SpecRow label="USB Flow" value="Stock 373B:1122 (96 96 96 98) → Boot 373B:210D → LeiifaMLv2 373B:1123" mono />
                  <SpecRow label="Image Checks" value="SHA-256 · 0x55555555 header checksum · Cortex-M4 vectors · Page-0 MD60 CRC32" mono last />
                </div>
              </details>

              {/* Required Confirmation Checkbox */}
              <label className="flex items-start gap-3 pt-1 cursor-pointer">
                <input
                  type="checkbox"
                  checked={overwriteAck}
                  onChange={(e) => setOverwriteAck(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[var(--accent)] cursor-pointer shrink-0"
                />
                <span className="text-[13px] font-medium text-ink leading-snug">
                  I understand flashing LeiifaMLv2 {manifest.custom.version} overwrites Stock HE 1.01,
                  erases Stock settings, and I have saved my{' '}
                  <code className="font-mono text-accent">stock-default.json</code> backup.
                </span>
              </label>

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#1E2430] pt-4">
                <span className="text-[12px] text-muted">
                  Guided 3-step WebHID flow: Enter Recovery Bootloader → Write Verified Firmware → Reconnect
                </span>
                <Button
                  variant="primary"
                  icon="quick"
                  disabled={!overwriteAck || loadingCustomBin}
                  onClick={() =>
                    handleOpenCustomFlashWizard(
                      `Upgrade to LeiifaMLv2 ${manifest.custom.version}`,
                      'Guided 3-step verified WebHID upgrade from Stock (HE 1.01) to LeiifaMLv2.',
                    )
                  }
                >
                  {loadingCustomBin
                    ? 'Verifying Bundled Image…'
                    : `Upgrade to LeiifaMLv2 ${manifest.custom.version} (Guided 3-Step)`}
                </Button>
              </div>
            </div>
          </section>

          {/* Section 3: Import Stock Config (stock-default.json Dropbox) */}
          <section className="border-t border-[#1E232E] pt-8">
            <StockImportDropbox onImport={runStockImport} />
          </section>

          {/* Section 4: Reset Stock to Factory Default */}
          <section className="border-t border-[#1E232E] pt-8">
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between rounded-xl border border-bad-border/70 bg-[#171115] p-5">
              <div className="max-w-[64ch]">
                <h2 className="font-display text-[15px] font-semibold text-ink">
                  Reset Stock to Factory Default
                </h2>
                <p className="mt-1 text-[12.5px] leading-relaxed text-body">
                  Clears all saved Stock keyboard settings and immediately reboots back to factory
                  defaults.
                </p>
              </div>
              <Button
                variant="danger"
                icon="trash"
                onClick={() => setResetModalOpen(true)}
              >
                Reset Stock to Factory Default…
              </Button>
            </div>
          </section>
        </div>
      )}

      {/* ==================================================================== */}
      {/* MODE 2: BOOTLOADER / RECOVERY MODE (373B:210D)                       */}
      {/* ==================================================================== */}
      {mode === 'bootloader' && (
        <div className="flex flex-col gap-7">
          <InfoBox
            tone="warn"
            icon="warning"
            title="Recovery Bootloader Mode"
          >
            Factory recovery bootloader stays protected. Your keyboard is waiting safely for a
            verified firmware image: flash the bundled LeiifaMLv2{' '}
            <code className="font-mono">{manifest.custom.version}</code> build below or drop your
            own verified Stock HE 1.01 <code className="font-mono">.bin</code>.
          </InfoBox>

          <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
            {/* Option A: 1-Click Verified LeiifaMLv2 */}
            <div className="flex flex-col gap-4 rounded-xl border border-accent/45 bg-[#141821] p-5">
              <div>
                <h2 className="font-display text-[16px] font-semibold text-ink">
                  Flash Verified LeiifaMLv2 {manifest.custom.version}
                </h2>
                <p className="mt-1 text-[12.5px] text-muted">
                  Fetches the bundled LeiifaMLv2 firmware and verifies integrity and hardware
                  compatibility locally before flashing.
                </p>
              </div>

              <div className="border-t border-[#1E2430] pt-2">
                <SpecRow label="Version" value={`LeiifaMLv2 ${manifest.custom.version}`} mono />
                <SpecRow
                  label="Size / Pages"
                  value={`${manifest.custom.size.toLocaleString()} B · ${manifest.custom.pages} pages`}
                  mono
                />
                <SpecRow label="Integrity" value="SHA-256 & CRC32 Verified" last />
              </div>

              <details className="rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px]">
                <summary className="cursor-pointer select-none font-medium text-muted hover:text-ink">
                  Technical verification details
                </summary>
                <div className="mt-2 flex flex-col border-t border-line-subtle pt-1">
                  <SpecRow label="Pinned SHA-256" value={manifest.custom.sha256} mono />
                  <SpecRow label="Load Base" value="0x08010000 (Bootloader 0x08000000–0x08007FFF protected)" mono />
                  <SpecRow label="USB VID:PID" value="Boot 373B:210D → LeiifaMLv2 373B:1123" mono />
                  <SpecRow label="Checks" value="SHA-256 · Header checksum · Cortex-M4 vectors · Page-0 MD60 CRC32" mono last />
                </div>
              </details>

              <div className="mt-auto pt-2">
                <Button
                  variant="primary"
                  icon="quick"
                  className="w-full h-10"
                  disabled={loadingCustomBin}
                  onClick={() =>
                    handleOpenCustomFlashWizard(
                      `Recover with LeiifaMLv2 ${manifest.custom.version}`,
                      'Direct verified flash onto your keyboard while in recovery bootloader mode.',
                    )
                  }
                >
                  {loadingCustomBin
                    ? 'Verifying Bundled Image…'
                    : `1-Click Flash Verified LeiifaMLv2 ${manifest.custom.version}`}
                </Button>
              </div>
            </div>

            {/* Option B: Drag-and-Drop Verified Stock HE 1.01 .bin */}
            <div className="flex flex-col gap-4 rounded-xl border border-[#1E2430] bg-[#12161E] p-5">
              <div>
                <h2 className="font-display text-[16px] font-semibold text-ink">
                  Flash Your Verified Stock HE 1.01 .bin
                </h2>
                <p className="mt-1 text-[12.5px] text-muted">
                  Bring your own official Stock HE 1.01 .bin from cdn.atk.pro. Verified locally in
                  your browser before unlocking flash.
                </p>
              </div>

              <StockBinVerifierDropzone
                title="Drop Stock HE 1.01 .bin"
                officialDownloadUrl={manifest.stock.officialDownloadUrl}
                expectedSha256={manifest.stock.expectedSha256}
                expectedSha256Prefix={manifest.stock.expectedSha256Prefix}
                verifiedBin={verifiedStockBin}
                onVerified={setVerifiedStockBin}
                compact
              />

              <div className="mt-auto pt-2">
                <Button
                  variant="secondary"
                  icon="backup"
                  className="w-full h-10"
                  disabled={!verifiedStockBin?.result.ok}
                  onClick={() =>
                    handleOpenStockFlashWizard(
                      'Recover with Factory Stock HE 1.01',
                      'Direct verified flash of your locally verified Stock HE 1.01 .bin.',
                    )
                  }
                >
                  {verifiedStockBin?.result.ok
                    ? `Flash Verified ${verifiedStockBin.fileName}`
                    : 'Verify Stock .bin Above to Unlock Flash'}
                </Button>
              </div>
            </div>
          </div>

          {/* Last-Resort BOOT0 ROM DFU Recovery Note (clean hairline section, no extra box) */}
          <div className="flex flex-col gap-2.5 border-t border-[#1E232E] pt-5 text-[12.5px] leading-relaxed text-muted">
            <div>
              <strong className="text-ink">Last-Resort Hardware Recovery:</strong> Even on
              mid-flash power loss, the factory recovery bootloader stays protected and
              automatically catches incomplete flashes so you can reconnect and retry. As an
              absolute last resort, hold the PCB <code className="font-mono text-ink">BOOT0</code>{' '}
              pad while plugging USB-C to enter hardware ROM DFU recovery.
            </div>
            <details className="rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px]">
              <summary className="cursor-pointer select-none font-medium text-muted hover:text-ink">
                Technical verification details
              </summary>
              <div className="mt-2 flex flex-col border-t border-line-subtle pt-1">
                <SpecRow label="Protected Bootloader" value="0x08000000–0x08007FFF (32 KB)" mono />
                <SpecRow label="IAP Recovery USB ID" value="373B:210D" mono />
                <SpecRow label="AT32F405 ROM DFU" value="2E3C:DF11 (Artery ISP / dfu-util)" mono last />
              </div>
            </details>
          </div>
        </div>
      )}

      {/* ==================================================================== */}
      {/* MODE 3: LEIIFAMLv2 MODE                                              */}
      {/* ==================================================================== */}
      {mode === 'custom' && (
        <div className="flex flex-col gap-9">
          {/* Installed LeiifaMLv2 vs Pinned Manifest */}
          <section className="flex flex-col gap-4">
            <div className="flex flex-wrap items-baseline justify-between gap-3">
              <div>
                <h2 className="font-display text-[16px] font-semibold text-ink">
                  LeiifaMLv2 ({customStatus?.versionString ?? manifest.custom.version})
                </h2>
                <p className="mt-0.5 max-w-[70ch] text-[13px] text-muted">
                  {manifest.custom.releaseNotes}
                </p>
              </div>
              <StatusPill tone={isCustomLatest ? 'ok' : 'warn'}>
                {isCustomLatest ? 'Latest Installed' : 'Update Available'}
              </StatusPill>
            </div>

            <div className="rounded-xl border border-[#1E2430] bg-[#12161E] p-5 flex flex-col gap-5">
              <div className="grid grid-cols-1 gap-6 md:grid-cols-2">
                <div>
                  <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-[0.07em] text-muted">
                    Installed on Keyboard
                  </div>
                  <SpecRow
                    label="Firmware"
                    value={`LeiifaMLv2 ${customStatus?.versionString ?? 'Reading…'}`}
                    mono
                  />
                  <SpecRow
                    label="Protocol"
                    value={`LeiifaMLv2 HID (${customStatus?.protocolVersion ?? customRelease?.protocolVersion ?? 'v1.08'})`}
                    mono
                  />
                  <SpecRow label="Connection Mode" value="LeiifaMLv2 WebHID" />
                  <SpecRow
                    label="Polling / Scan"
                    value={(() => {
                      const usb = customStatus?.options.highPollingRateEnabled
                        ? '8 kHz USB HS'
                        : '1 kHz USB';
                      const hz = customStatus?.measuredScanHz;
                      if (hz != null && Number.isFinite(hz) && hz > 0) {
                        return `${usb} · ${Math.round(hz).toLocaleString()} Hz Hall`;
                      }
                      if (customStatus?.health) {
                        return `${usb} · ${customStatus.health.sysclkMhz} MHz WFI`;
                      }
                      return `${usb} · ~4.0 kHz Hall`;
                    })()}
                    mono
                    last
                  />
                </div>

                <div>
                  <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-[0.07em] text-muted">
                    Pinned Release
                  </div>
                  <SpecRow label="Target Version" value={`LeiifaMLv2 ${manifest.custom.version}`} mono />
                  <SpecRow
                    label="Image Size"
                    value={`${manifest.custom.size.toLocaleString()} B (${manifest.custom.pages} pages)`}
                    mono
                  />
                  <SpecRow
                    label="Verification"
                    value="SHA-256 & CRC32 Checked"
                    last
                  />
                </div>
              </div>

              <details className="rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px]">
                <summary className="cursor-pointer select-none font-medium text-muted hover:text-ink">
                  Technical verification details
                </summary>
                <div className="mt-2 flex flex-col border-t border-line-subtle pt-1">
                  <SpecRow label="USB VID:PID" value="LeiifaMLv2 373B:1123 (0xFFAB / 0x00AB) · Boot 373B:210D · Stock 373B:1122" mono />
                  <SpecRow label="Pinned SHA-256" value={manifest.custom.sha256} mono />
                  <SpecRow label="App Load Base" value="0x08010000 (Bootloader 0x08000000–0x08007FFF protected)" mono />
                  <SpecRow label="Flash Sequence" value="Reboot 0x02 → Bootloader 373B:210D → Verified IAP · Calibration safe below 0x0802E000" mono last />
                </div>
              </details>

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#1E2430] pt-4">
                <span className="text-[12px] text-muted">
                  Reboots into recovery bootloader, flashes verified firmware, and reconnects.
                  Your onboard profiles and key calibration stay safe.
                </span>
                <Button
                  variant={isCustomLatest ? 'secondary' : 'primary'}
                  icon="quick"
                  disabled={loadingCustomBin}
                  onClick={() =>
                    handleOpenCustomFlashWizard(
                      isCustomLatest
                        ? `Reflash LeiifaMLv2 ${manifest.custom.version}`
                        : `Upgrade to LeiifaMLv2 ${manifest.custom.version}`,
                      'Reboots into recovery bootloader, flashes verified LeiifaMLv2 firmware, and reconnects.',
                    )
                  }
                >
                  {loadingCustomBin
                    ? 'Verifying Image…'
                    : isCustomLatest
                    ? `Reflash LeiifaMLv2 ${manifest.custom.version}`
                    : `Upgrade to LeiifaMLv2 ${manifest.custom.version}`}
                </Button>
              </div>
            </div>
          </section>

          {/* Revert to Factory Stock HE 1.01 */}
          <section className="flex flex-col gap-4 border-t border-[#1E232E] pt-8">
            <div className="flex flex-wrap items-baseline justify-between gap-3">
              <div>
                <h2 className="font-display text-[16px] font-semibold text-ink">
                  Revert to Factory Stock HE 1.01
                </h2>
                <p className="mt-0.5 text-[13px] text-muted">
                  Return your MAD60 HE V2 to official MADLIONS Factory Stock HE 1.01 using your
                  own locally verified .bin file.
                </p>
              </div>
              {verifiedStockBin && <StatusPill tone="ok">Stock .bin Verified</StatusPill>}
            </div>

            <div className="rounded-xl border border-[#1E2430] bg-[#12161E] p-5 flex flex-col gap-4">
              <StockBinVerifierDropzone
                title="Verify Official Stock HE 1.01 .bin Before Reverting"
                officialDownloadUrl={manifest.stock.officialDownloadUrl}
                expectedSha256={manifest.stock.expectedSha256}
                expectedSha256Prefix={manifest.stock.expectedSha256Prefix}
                verifiedBin={verifiedStockBin}
                onVerified={setVerifiedStockBin}
              />

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#1E2430] pt-4">
                <span className="text-[12px] text-muted">
                  After reverting to Stock firmware, drop your saved{' '}
                  <code className="font-mono text-body">stock-default.json</code> into the Stock
                  Import Dropbox to restore your settings.
                </span>
                <Button
                  variant="secondary"
                  icon="backup"
                  disabled={!verifiedStockBin?.result.ok}
                  onClick={() =>
                    handleOpenStockFlashWizard(
                      'Revert to Factory Stock HE 1.01',
                      'Reboots into recovery bootloader, flashes your verified Stock HE 1.01 .bin, and reconnects.',
                    )
                  }
                >
                  Revert to Verified Stock HE 1.01
                </Button>
              </div>
            </div>
          </section>
        </div>
      )}

      {/* Guided 3-Step IAP Flash Wizard Modal */}
      <FirmwareFlashWizard
        open={wizardJob !== null}
        job={wizardJob}
        currentMode={mode}
        isDemo={isDemo}
        onClose={() => setWizardJob(null)}
        onRebootToBootloader={rebootCurrentDeviceToBootloader}
        onSelectBootloaderDevice={() => connectWebHid('bootloader')}
        onExecuteFlash={executeIapFlash}
        onReconnectTarget={handleReconnectAfterFlash}
        onFlashBusyChange={setFlashInProgress}
      />

      {/* Red Confirmation Modal for Stock Factory Reset */}
      <Modal
        open={resetModalOpen}
        onClose={() => setResetModalOpen(false)}
        closable={!resettingFactory}
        title="Reset Stock HE 1.01 to Factory Default?"
        maxWidthClass="max-w-[520px]"
      >
        <div className="flex flex-col gap-4">
          <InfoBox
            tone="bad"
            icon="warning"
            title="Wipe All Stock Settings & Reboot"
          >
            This clears all onboard Stock settings and immediately reboots your keyboard. Every
            Stock actuation, Rapid Trigger, switch type, lighting, keymap, and macro customization
            will be erased back to factory defaults.
          </InfoBox>

          {!stockBackupSaved && (
            <InfoBox tone="warn" icon="backup" title="Backup Recommended First">
              You haven&apos;t saved <code className="font-mono text-ink">stock-default.json</code>{' '}
              in this session yet. Cancel and click{' '}
              <strong className="text-ink">Backup Current Stock Config</strong> first if you want
              to keep your settings.
            </InfoBox>
          )}

          <div className="flex items-center justify-end gap-2.5 border-t border-line-subtle pt-3">
            <Button
              variant="secondary"
              disabled={resettingFactory}
              onClick={() => setResetModalOpen(false)}
            >
              Cancel
            </Button>
            <Button
              variant="danger"
              icon="trash"
              disabled={resettingFactory}
              onClick={handleConfirmFactoryReset}
            >
              {resettingFactory
                ? 'Factory Resetting Keyboard…'
                : 'Wipe Settings & Reboot'}
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
