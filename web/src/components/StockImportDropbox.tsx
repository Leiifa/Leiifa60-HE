import { useRef, useState } from 'react';
import {
  DEFAULT_STOCK_IMPORT_SECTIONS,
  STOCK_IMPORT_SECTIONS,
  parseAndValidateStockBackup,
  type StockBackupValidationResult,
  type StockImportResult,
  type StockImportSectionId,
  type StockProgress,
} from '@/stock';
import { Icon } from './Icon';
import {
  Button,
  CapsLabel,
  Card,
  HelpDot,
  InfoBox,
  StatusPill,
} from './ui';

export interface StockImportDropboxProps {
  onImport: (
    json: string,
    sections: readonly StockImportSectionId[],
    onProgress?: (p: StockProgress) => void,
  ) => Promise<StockImportResult>;
  disabled?: boolean;
}

export function StockImportDropbox({
  onImport,
  disabled = false,
}: StockImportDropboxProps) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const [fileName, setFileName] = useState<string | null>(null);
  const [rawJson, setRawJson] = useState<string | null>(null);
  const [validation, setValidation] = useState<StockBackupValidationResult | null>(null);
  const [selected, setSelected] = useState<Set<StockImportSectionId>>(
    () => new Set(DEFAULT_STOCK_IMPORT_SECTIONS),
  );
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<StockProgress | null>(null);
  const [result, setResult] = useState<StockImportResult | null>(null);

  const handleFile = async (file: File) => {
    setResult(null);
    setProgress(null);
    const text = await file.text();
    const parsed = parseAndValidateStockBackup(text);
    setFileName(file.name);
    setRawJson(text);
    setValidation(parsed);
  };

  const toggleSection = (id: StockImportSectionId) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleRunImport = async () => {
    if (!rawJson || !validation?.ok || selected.size === 0) return;
    setRunning(true);
    setResult(null);
    try {
      const res = await onImport(rawJson, Array.from(selected), (p) =>
        setProgress(p),
      );
      setResult(res);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setResult({
        ok: false,
        appliedSections: [],
        skippedSections: Array.from(selected),
        verifiedSections: [],
        warnings: [],
        errors: [msg],
        blockedSwitchKeys: [],
      });
    } finally {
      setRunning(false);
    }
  };

  const verifiedSections = STOCK_IMPORT_SECTIONS.filter((s) => s.hardwareVerified);
  const optInSections = STOCK_IMPORT_SECTIONS.filter((s) => !s.hardwareVerified);

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-baseline justify-between gap-3">
        <div>
          <h2 className="font-display text-[16px] font-semibold text-ink">
            Import Stock Config (stock-default.json)
          </h2>
          <p className="mt-0.5 text-[13px] text-muted">
            Selectively restore a saved backup onto Stock HE 1.01 with read-back verification.
          </p>
        </div>
        {validation?.ok ? (
          <StatusPill tone="ok">Valid Backup Loaded</StatusPill>
        ) : (
          <span className="font-mono text-[11.5px] text-muted">
            Stock HE 1.01 only
          </span>
        )}
      </div>

      <Card className="flex flex-col gap-4">
        {/* Hardware Safety Notice */}
        <div className="flex items-start gap-2 text-[12.5px] leading-relaxed text-body">
          <p className="flex-1">
            Safety filters always active: incompatible low-profile switch types (10 &amp; 11) are{' '}
            <strong className="text-ink">automatically skipped</strong> to prevent dead keys, and
            unused key matrix slots stay untouched.
          </p>
          <HelpDot title="Technical detail: On Stock HE 1.01 (373B:1122), switch types 10 and 11 trigger a NULL switch vtable dead-key bug, and empty matrix slot (2,12) is always preserved untouched." />
        </div>

      {/* Drag & Drop Zone */}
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
        onClick={() => fileInputRef.current?.click()}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            fileInputRef.current?.click();
          }
        }}
        className={`flex flex-col items-center justify-center gap-2 rounded-xl border-2 border-dashed px-4 py-6 text-center transition-colors cursor-pointer ${
          dragging
            ? 'border-accent bg-panel-hi'
            : validation?.ok
            ? 'border-ok-border bg-ok-bg/40 hover:border-ok'
            : validation && !validation.ok
            ? 'border-bad-border bg-bad-bg/40'
            : 'border-line bg-field hover:border-muted'
        }`}
      >
        <input
          ref={fileInputRef}
          type="file"
          accept=".json,application/json"
          className="hidden"
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) void handleFile(f);
            e.target.value = '';
          }}
        />
        <Icon
          name={validation?.ok ? 'check' : 'backup'}
          size={22}
          className={validation?.ok ? 'text-ok' : 'text-accent'}
        />
        <div className="text-[13px] font-semibold text-ink">
          {fileName
            ? `Loaded: ${fileName}`
            : 'Drop stock-default.json here or click to browse'}
        </div>
        <div className="text-[12px] text-muted">
          Compatible with Leiifa60 HE Web and desktop madctl / leiifa60-he backup JSON files.
        </div>
      </div>

      {/* Validation Errors / Warnings */}
      {validation && !validation.ok && (
        <InfoBox tone="bad" icon="warning" title="Invalid Stock backup JSON">
          <ul className="list-disc pl-4 space-y-0.5">
            {validation.errors.map((err, i) => (
              <li key={i}>{err}</li>
            ))}
          </ul>
        </InfoBox>
      )}

      {validation?.ok && (
        <>
          <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line-subtle bg-field px-3 py-2 text-[12px]">
            <span className="text-muted">Device:</span>
            <span className="font-mono text-ink">{validation.backup?.device}</span>
            <span className="text-line">|</span>
            <span className="text-muted">HE Version:</span>
            <span className="font-mono text-ink">
              {validation.backup?.he_version}
            </span>
            {validation.blockedSwitchTypeCount > 0 && (
              <>
                <span className="text-line">|</span>
                <StatusPill tone="warn" dot={false}>
                  {validation.blockedSwitchTypeCount} incompatible switch type (10/11) key(s)
                  will be skipped
                </StatusPill>
              </>
            )}
          </div>

          {validation.warnings.length > 0 && (
            <InfoBox tone="warn" icon="warning" title="Validation Warnings">
              <ul className="list-disc pl-4 space-y-0.5 text-[12px]">
                {validation.warnings.map((w, i) => (
                  <li key={i}>{w}</li>
                ))}
              </ul>
            </InfoBox>
          )}
        </>
      )}

      {/* Section Checkboxes — clean flat columns separated by hairline */}
      <div className="grid grid-cols-1 gap-6 border-t border-[#1E2430] pt-4 lg:grid-cols-2">
        {/* Hardware-Verified Sections (Default Checked) */}
        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2 pb-1.5 border-b border-[#1A1F2A]">
            <CapsLabel>Hardware-Verified Sections</CapsLabel>
            <StatusPill tone="ok" dot={false}>
              Read-Back Verified
            </StatusPill>
          </div>
          {verifiedSections.map((sec) => {
            const checked = selected.has(sec.id);
            return (
              <label
                key={sec.id}
                className="flex items-start gap-2.5 rounded-md p-1.5 hover:bg-panel-hi/60 cursor-pointer"
              >
                <input
                  type="checkbox"
                  checked={checked}
                  disabled={running}
                  onChange={() => toggleSection(sec.id)}
                  className="mt-0.5 h-4 w-4 accent-[var(--accent)] cursor-pointer"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="text-[12.5px] font-semibold text-ink">
                      {sec.label}
                    </span>
                    <span className="rounded bg-ok-bg border border-ok-border px-1.5 py-0 text-[10px] font-medium text-ok">
                      Read-back
                    </span>
                  </div>
                  <p className="text-[11.5px] text-muted leading-snug">
                    {sec.description}
                  </p>
                </div>
              </label>
            );
          })}
        </div>

        {/* Read-Only-Tested Opt-In Sections (Unchecked by default) */}
        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2 pb-1.5 border-b border-[#1A1F2A]">
            <CapsLabel>Opt-In Sections</CapsLabel>
            <StatusPill tone="warn" dot={false}>
              Read-Only Tested
            </StatusPill>
          </div>
          {optInSections.map((sec) => {
            const checked = selected.has(sec.id);
            return (
              <label
                key={sec.id}
                className="flex items-start gap-2.5 rounded-md p-1.5 hover:bg-panel-hi/60 cursor-pointer"
              >
                <input
                  type="checkbox"
                  checked={checked}
                  disabled={running}
                  onChange={() => toggleSection(sec.id)}
                  className="mt-0.5 h-4 w-4 accent-[var(--accent)] cursor-pointer"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="text-[12.5px] font-semibold text-ink">
                      {sec.label}
                    </span>
                    <span className="rounded bg-warn-bg border border-warn-border px-1.5 py-0 text-[10px] font-medium text-warn">
                      Opt-in
                    </span>
                  </div>
                  <p className="text-[11.5px] text-muted leading-snug">
                    {sec.description}
                  </p>
                </div>
              </label>
            );
          })}
        </div>
      </div>

      {/* Live Progress */}
      {progress && (
        <div className="flex flex-col gap-1.5 rounded-lg border border-line bg-field p-3">
          <div className="flex items-center justify-between text-[12px]">
            <span className="font-medium text-ink">{progress.step}</span>
            <span className="font-mono text-accent">{progress.percent}%</span>
          </div>
          <div className="h-2 w-full rounded-full bg-track overflow-hidden">
            <div
              className="h-full bg-accent transition-[width] duration-150"
              style={{ width: `${progress.percent}%` }}
            />
          </div>
        </div>
      )}

      {/* Import Result */}
      {result && (
        <InfoBox
          tone={result.ok ? 'ok' : 'bad'}
          icon={result.ok ? 'check' : 'warning'}
          title={
            result.ok
              ? `Restored ${result.appliedSections.length} section(s) cleanly`
              : 'Stock restore completed with errors'
          }
        >
          <div className="flex flex-col gap-1 text-[12px]">
            {result.verifiedSections.length > 0 && (
              <div>
                Read-back verified:{' '}
                <span className="font-mono text-ink">
                  {result.verifiedSections.join(', ')}
                </span>
              </div>
            )}
            {result.blockedSwitchKeys.length > 0 && (
              <div className="text-warn">
                Incompatible switch types (10 &amp; 11) skipped on{' '}
                {result.blockedSwitchKeys.length} key(s) to prevent dead keys.
              </div>
            )}
            {result.warnings.map((w, i) => (
              <div key={i} className="text-body">
                • {w}
              </div>
            ))}
            {result.errors.map((e, i) => (
              <div key={i} className="text-bad">
                • {e}
              </div>
            ))}
          </div>
        </InfoBox>
      )}

      {/* Action Footer */}
      <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
        <span className="text-[12px] text-muted">
          {selected.size} of {STOCK_IMPORT_SECTIONS.length} sections selected
        </span>
        <div className="flex items-center gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={running}
            onClick={() => setSelected(new Set(DEFAULT_STOCK_IMPORT_SECTIONS))}
          >
            Reset to Safe Defaults
          </Button>
          <Button
            variant="primary"
            icon="backup"
            disabled={disabled || running || !validation?.ok || selected.size === 0}
            onClick={handleRunImport}
          >
            {running
              ? 'Restoring Sections…'
              : `Restore ${selected.size} Selected Section${selected.size === 1 ? '' : 's'}`}
          </Button>
        </div>
      </div>
      </Card>
    </div>
  );
}
