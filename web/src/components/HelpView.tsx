import { useMemo, useState } from 'react';
import {
  HELP_LINUX_UDEV_INSTALL_CMD,
  HELP_LINUX_UDEV_RULE,
  HELP_OFFICIAL_STOCK_URL,
  searchHelpContent,
  type HelpSectionCategory,
} from '@/data/helpContent';
import { NATIVE_RELEASE_URL } from '@/theme/tokens';
import { isWebHidSupported } from '@/hid';
import { useStudio } from '@/state/studioStore';
import { Icon } from '@/components/Icon';
import { Button, CapsLabel, Card, CardTitle, InfoBox, SpecRow, StatusPill } from '@/components/ui';

const CATEGORIES: readonly (HelpSectionCategory | 'All')[] = [
  'All',
  'Performance',
  'Lighting',
  'Remap & Macros',
  'Advanced Keys',
  'Browser & USB',
  'Firmware & Recovery',
];

const SHORTCUTS_LEFT: readonly { action: string; keys: readonly string[] }[] = [
  { action: 'Undo draft edit', keys: ['Ctrl', '+', 'Z'] },
  { action: 'Redo draft edit', keys: ['Ctrl', '+', 'Y'] },
  { action: 'Review & Save changes', keys: ['Ctrl', '+', 'S'] },
  { action: 'Select all keys', keys: ['Ctrl', '+', 'A'] },
];

const SHORTCUTS_RIGHT: readonly { action: string; keys: readonly string[] }[] = [
  { action: 'Close dialog / deselect', keys: ['Esc'] },
  { action: 'Multi-select keys', keys: ['Ctrl', '+', 'Click'] },
  { action: 'Range select keys', keys: ['Shift', '+', 'Click'] },
  { action: 'Inspect live press depth', keys: ['Hold Key'] },
];

export function HelpView() {
  const { source, setActiveTab, addToast } = useStudio();
  const [query, setQuery] = useState('');
  const [activeCategory, setActiveCategory] = useState<HelpSectionCategory | 'All'>('All');
  const [openFaqIds, setOpenFaqIds] = useState<ReadonlySet<string>>(
    () => new Set(['faq-chip-vs-local', 'faq-unplugged-mid-flash']),
  );
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const webHidOk = isWebHidSupported();

  const filtered = useMemo(() => {
    const base = searchHelpContent(query);
    if (activeCategory === 'All') return base;
    return {
      sections: base.sections.filter((s) => s.category === activeCategory),
      faq: base.faq.filter((f) => f.category === activeCategory),
      glossary: base.glossary.filter((g) => g.category === activeCategory),
    };
  }, [query, activeCategory]);

  const totalMatches =
    filtered.sections.length + filtered.faq.length + filtered.glossary.length;

  const copyText = async (id: string, text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedId(id);
      addToast('ok', `Copied ${label}`, 'Ready to paste into your terminal.');
      window.setTimeout(() => {
        setCopiedId((cur) => (cur === id ? null : cur));
      }, 2200);
    } catch {
      addToast('warn', 'Clipboard unavailable', 'Select and copy the command manually.');
    }
  };

  const toggleFaq = (id: string) => {
    setOpenFaqIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  return (
    <div className="flex flex-col gap-4">
      {/* Hero Banner & Search Bar */}
      <Card>
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex min-w-0 items-center gap-3.5">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl border border-[#272E3D] bg-[#0E1116]">
              <Icon name="leiifa-mark" size={24} className="text-accent" />
            </div>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-[18px] font-bold tracking-[-0.01em] text-ink">
                  Help & Guide
                </h2>
                {source === 'demo' && <StatusPill tone="accent">Demo Mode</StatusPill>}
              </div>
              <p className="mt-0.5 text-[12.5px] text-muted">
                Plain-English guide to Hall-Effect tuning, 32-Slot Advanced Keys, LeiifaMLv2 Lighting,
                WebHID permissions, and brick-proof IAP recovery.
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <Button variant="secondary" size="sm" icon="warning" onClick={() => setActiveTab('firmware')}>
              Firmware Hub
            </Button>
            <Button variant="secondary" size="sm" icon="settings" onClick={() => setActiveTab('settings')}>
              Settings & Backups
            </Button>
          </div>
        </div>

        {/* Search & Category Filter */}
        <div className="mt-4 flex flex-col gap-2.5 border-t border-[#1E2430] pt-4">
          <div className="relative flex items-center">
            <Icon
              name="search"
              size={15}
              className="pointer-events-none absolute left-3 text-muted"
            />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search actuation, Rapid Trigger, SOCD, DKS, Tachyon, Linux udev, BOOT0…"
              className="h-9 w-full rounded-lg border border-[#272E3D] bg-[#0E1116] pl-9 pr-9 text-[13px] text-ink placeholder:text-muted focus:border-accent focus:outline-none"
            />
            {query && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setQuery('')}
                className="absolute right-2.5 flex h-6 w-6 items-center justify-center rounded text-muted hover:bg-[#191E28] hover:text-ink cursor-pointer"
              >
                <Icon name="close" size={12} />
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {CATEGORIES.map((cat) => {
              const on = activeCategory === cat;
              return (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setActiveCategory(cat)}
                  className={`rounded-md border px-2.5 py-1 text-[11.5px] font-medium transition-colors cursor-pointer ${
                    on
                      ? 'border-accent bg-accent text-on-accent font-semibold'
                      : 'border-[#1E2430] bg-[#0E1116] text-muted hover:border-[#272E3D] hover:text-ink'
                  }`}
                >
                  {cat}
                </button>
              );
            })}
          </div>
        </div>
      </Card>

      {/* No Results */}
      {totalMatches === 0 && (
        <Card className="py-10 text-center">
          <p className="text-[13.5px] font-medium text-ink">
            No help topics matched “{query.trim()}”.
          </p>
          <p className="mt-1 text-[12.5px] text-muted">
            Try searching for “Rapid Trigger”, “SOCD”, “Tachyon”, “udev”, or “BOOT0”.
          </p>
          <div className="mt-3">
            <Button
              size="sm"
              onClick={() => {
                setQuery('');
                setActiveCategory('All');
              }}
            >
              Reset Filters
            </Button>
          </div>
        </Card>
      )}

      {/* Feature Guides Grid */}
      {filtered.sections.length > 0 && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          {filtered.sections.map((section) => (
            <Card key={section.id} className="flex flex-col gap-3">
              <CardTitle
                icon={section.icon}
                subtitle={section.summary}
                action={<StatusPill tone="neutral" dot={false}>{section.category}</StatusPill>}
              >
                {section.title}
              </CardTitle>

              <ul className="flex flex-col gap-2 border-t border-[#1E2430] pt-3 text-[12.5px] leading-relaxed text-body">
                {section.bullets.map((bullet, idx) => (
                  <li key={idx} className="flex items-start gap-2">
                    <span className="mt-2 h-1.5 w-1.5 shrink-0 rounded-full bg-accent" />
                    <span>{bullet}</span>
                  </li>
                ))}
              </ul>

              {section.codeBlock && (
                <div className="mt-1 border-t border-[#1E2430] pt-3">
                  <div className="mb-1.5 flex items-center justify-between gap-2">
                    <CapsLabel>{section.codeBlock.label}</CapsLabel>
                    <Button
                      size="sm"
                      variant="secondary"
                      icon={copiedId === section.id ? 'check' : 'doc'}
                      onClick={() =>
                        void copyText(section.id, section.codeBlock!.code, 'udev install command')
                      }
                    >
                      {copiedId === section.id ? 'Copied' : 'Copy Command'}
                    </Button>
                  </div>
                  <pre className="overflow-x-auto rounded-md border border-[#1E2430] bg-[#0E1116] p-2.5 font-mono text-[11px] leading-relaxed text-ink">
                    {section.codeBlock.code}
                  </pre>
                </div>
              )}
            </Card>
          ))}
        </div>
      )}

      {/* Glossary (flat hairline rows) */}
      {filtered.glossary.length > 0 && (
        <Card className="flex flex-col gap-3">
          <CardTitle subtitle="Quick definitions for Hall-Effect, Advanced Keys, Lighting, and Bootloader terminology.">
            Feature Glossary
          </CardTitle>
          <div className="grid grid-cols-1 gap-x-6 divide-y divide-[#1E2430] border-t border-[#1E2430] sm:grid-cols-2">
            {filtered.glossary.map((item) => (
              <div key={item.term} className="flex flex-col gap-1 py-2.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[13px] font-semibold text-ink">{item.term}</span>
                  <span className="font-mono text-[10.5px] font-bold text-accent">
                    {item.short}
                  </span>
                </div>
                <p className="text-[12px] leading-relaxed text-muted">{item.definition}</p>
              </div>
            ))}
          </div>
        </Card>
      )}

      {/* Frequently Asked Questions (flat divide-y list, zero nested cards) */}
      {filtered.faq.length > 0 && (
        <Card className="flex flex-col gap-3">
          <CardTitle subtitle="Answers to common WebHID, compatibility, and safety questions.">
            Frequently Asked Questions
          </CardTitle>
          <div className="flex flex-col divide-y divide-[#1E2430] border-t border-[#1E2430]">
            {filtered.faq.map((item) => {
              const isOpen = openFaqIds.has(item.id) || query.trim().length > 0;
              return (
                <div key={item.id} className="py-1">
                  <button
                    type="button"
                    onClick={() => toggleFaq(item.id)}
                    className="flex w-full items-center justify-between gap-3 py-2 text-left hover:text-accent cursor-pointer"
                  >
                    <span className="text-[13px] font-semibold text-ink">{item.question}</span>
                    <Icon
                      name={isOpen ? 'chev-up' : 'chev-down'}
                      size={15}
                      className="shrink-0 text-muted"
                    />
                  </button>
                  {isOpen && (
                    <div className="pb-2.5 text-[12.5px] leading-relaxed text-body">
                      {item.answer}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </Card>
      )}

      {/* System, Linux udev, Recovery & Native Desktop Cards */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* WebHID & Linux udev Quick Reference */}
        <Card className="flex flex-col gap-3">
          <CardTitle
            subtitle="Zero-install browser USB communication on Windows, macOS, and Linux."
            action={
              <StatusPill tone={webHidOk ? 'ok' : 'warn'}>
                {webHidOk ? 'WebHID Ready' : 'Unsupported Browser'}
              </StatusPill>
            }
          >
            WebHID & Linux Setup
          </CardTitle>

          {!webHidOk && (
            <InfoBox tone="warn" icon="warning" title="Chromium Browser Required">
              WebHID is only available in Google Chrome, Microsoft Edge, Brave, or Opera over HTTPS
              (or localhost). Firefox and Safari users can explore Demo Mode or use the native
              desktop app.
            </InfoBox>
          )}

          <div className="border-t border-[#1E2430] pt-1">
            <SpecRow label="Supported Hardware" value="MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7)" />
            <SpecRow label="LeiifaMLv2 USB ID" value="373B:1123 (0xFFAB / 0x00AB)" mono />
            <SpecRow label="Stock HE 1.01 USB ID" value="373B:1122 (0xFF60 / 0x0061)" mono />
            <SpecRow label="DuckBread IAP Bootloader" value="373B:210D (0x00FF / 0x0001)" mono />
            <SpecRow label="Last-Resort ROM DFU" value="2E3C:DF11 (BOOT0 PCB pad)" mono last />
          </div>

          <div className="border-t border-[#1E2430] pt-3">
            <div className="mb-1.5 flex items-center justify-between gap-2">
              <CapsLabel>Linux udev Rule (VID 373B)</CapsLabel>
              <Button
                size="sm"
                variant="secondary"
                icon={copiedId === 'udev-rule' ? 'check' : 'doc'}
                onClick={() => void copyText('udev-rule', HELP_LINUX_UDEV_RULE, 'Linux udev rule')}
              >
                {copiedId === 'udev-rule' ? 'Copied' : 'Copy Rule'}
              </Button>
            </div>
            <code className="block overflow-x-auto rounded-md border border-[#1E2430] bg-[#0E1116] px-2.5 py-2 font-mono text-[11px] text-ink">
              {HELP_LINUX_UDEV_RULE}
            </code>
            <div className="mt-2 flex items-center justify-between gap-2">
              <span className="text-[11px] text-muted">
                Or copy the full one-line install + reload command:
              </span>
              <Button
                size="sm"
                variant="ghost"
                icon={copiedId === 'udev-cmd' ? 'check' : 'doc'}
                onClick={() =>
                  void copyText('udev-cmd', HELP_LINUX_UDEV_INSTALL_CMD, 'one-line udev install')
                }
              >
                {copiedId === 'udev-cmd' ? 'Copied' : 'Copy One-Liner'}
              </Button>
            </div>
          </div>
        </Card>

        {/* Recovery Overview + Native Desktop Studio + Shortcuts */}
        <div className="flex flex-col gap-4">
          <Card className="flex flex-col gap-3">
            <CardTitle subtitle="Why MAD60 HE V2 flashing is recoverable even after an interrupted cable pull.">
              373B:210D & BOOT0 Recovery
            </CardTitle>
            <div className="flex flex-col gap-2 border-t border-[#1E2430] pt-3 text-[12.5px] leading-relaxed text-body">
              <p>
                <strong className="text-ink">Tier 1: DuckBread IAP (373B:210D)</strong> · The 32 KB
                factory bootloader at <code className="font-mono text-accent">0x08000000</code> is
                never touched. If a flash is interrupted, reconnect in the{' '}
                <button
                  type="button"
                  onClick={() => setActiveTab('firmware')}
                  className="font-semibold text-accent underline decoration-accent/50 hover:decoration-accent cursor-pointer"
                >
                  Firmware Hub
                </button>{' '}
                to reflash LeiifaMLv2 v2.12 or your verified Stock HE 1.01 image.
              </p>
              <p>
                <strong className="text-ink">Tier 2: Hardware BOOT0 DFU (2E3C:DF11)</strong> ·{' '}
                Unplug USB-C, bridge/hold the PCB <code className="font-mono text-ink">BOOT0</code>{' '}
                pad while reconnecting USB-C to enter Artery AT32 ROM USB DFU and recover via Artery
                ISP or <code className="font-mono text-ink">madctl</code>.
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2 border-t border-[#1E2430] pt-3">
              <a
                href={HELP_OFFICIAL_STOCK_URL}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1.5 rounded-md border border-[#272E3D] bg-[#191E28] px-3 py-1.5 text-[12px] font-medium text-ink hover:border-accent hover:text-accent"
              >
                <Icon name="backup" size={14} />
                Official Stock HE 1.01 CDN (.bin) ↗
              </a>
              <a
                href={NATIVE_RELEASE_URL}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1.5 rounded-md border border-[#272E3D] bg-[#191E28] px-3 py-1.5 text-[12px] font-medium text-ink hover:border-accent hover:text-accent"
              >
                <Icon name="doc" size={14} />
                Native Desktop leiifa60-he.exe ↗
              </a>
            </div>
          </Card>

          <Card className="flex flex-col gap-2.5">
            <CardTitle>Keyboard Shortcuts</CardTitle>
            <div className="grid grid-cols-1 gap-x-6 gap-y-1 border-t border-[#1E2430] pt-2 sm:grid-cols-2">
              {[SHORTCUTS_LEFT, SHORTCUTS_RIGHT].map((col, ci) => (
                <div key={ci} className="flex flex-col">
                  {col.map((row, idx) => (
                    <div
                      key={row.action}
                      className={`flex items-center justify-between gap-2 py-1.5 text-[12px] ${
                        idx + 1 < col.length ? 'border-b border-[#1E2430]' : ''
                      }`}
                    >
                      <span className="text-body">{row.action}</span>
                      <span className="flex shrink-0 items-center gap-1">
                        {row.keys.map((tok, ti) =>
                          tok === '+' ? (
                            <span key={ti} className="text-[10px] text-faint">
                              +
                            </span>
                          ) : (
                            <kbd
                              key={ti}
                              className="rounded border border-[#272E3D] bg-[#0E1116] px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-ink"
                            >
                              {tok}
                            </kbd>
                          ),
                        )}
                      </span>
                    </div>
                  ))}
                </div>
              ))}
            </div>
          </Card>
        </div>
      </div>
    </div>
  );
}

export default HelpView;
