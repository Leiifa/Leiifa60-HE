import { useEffect, useRef } from 'react';
import type { StudioDirtyTab } from '@/hid';
import type { StudioTab } from '@/state/studioStore';
import type { BoardFinishId } from '@/theme/tokens';
import { Icon, type IconName } from './Icon';
import { MiniKeyboard, StatusPill, type StatusTone } from './ui';

export type RailPillar = 'keys' | 'firmware' | 'setup' | 'help';

interface NavEntry {
  id: StudioTab;
  label: string;
  icon: IconName;
  dirtyKey?: StudioDirtyTab;
}

const KEYS_PAGES: readonly NavEntry[] = [
  { id: 'quick', label: 'Quick Settings', icon: 'quick', dirtyKey: 'quick' },
  { id: 'actuation', label: 'Actuation & RT', icon: 'actuation', dirtyKey: 'actuation' },
  { id: 'switches', label: 'Calibration', icon: 'switch', dirtyKey: 'switches' },
  { id: 'lighting', label: 'Lighting', icon: 'lighting', dirtyKey: 'lighting' },
  { id: 'remap', label: 'Remap & Macros', icon: 'remap', dirtyKey: 'remap' },
  { id: 'advanced', label: 'Advanced Keys', icon: 'advanced', dirtyKey: 'advanced' },
  { id: 'gamepad', label: 'Gamepad', icon: 'mouse', dirtyKey: 'gamepad' },
];

const FIRMWARE_PAGES: readonly NavEntry[] = [
  { id: 'firmware', label: 'Firmware Hub', icon: 'backup' },
];

const SETUP_PAGES: readonly NavEntry[] = [
  { id: 'settings', label: 'General & Backups', icon: 'general', dirtyKey: 'settings' },
];

const HELP_PAGES: readonly NavEntry[] = [
  { id: 'help', label: 'About & Guide', icon: 'info' },
];

export const STUDIO_NAV_ITEMS: readonly NavEntry[] = [
  ...KEYS_PAGES,
  ...FIRMWARE_PAGES,
  { id: 'settings', label: 'Settings & Backups', icon: 'settings', dirtyKey: 'settings' },
  { id: 'help', label: 'Help & Guide', icon: 'help' },
];

function pillarForTab(tab: StudioTab): RailPillar {
  if (tab === 'firmware') return 'firmware';
  if (tab === 'settings') return 'setup';
  if (tab === 'help') return 'help';
  return 'keys';
}

function panelMetaForPillar(pillar: RailPillar): {
  title: string;
  heading: string;
  items: readonly NavEntry[];
} {
  switch (pillar) {
    case 'firmware':
      return { title: 'Firmware Hub', heading: 'FIRMWARE', items: FIRMWARE_PAGES };
    case 'setup':
      return { title: 'Settings', heading: 'KEYBOARD SETTINGS', items: SETUP_PAGES };
    case 'help':
      return { title: 'Help & Guide', heading: 'HELP', items: HELP_PAGES };
    default:
      return { title: 'Keyboard Configuration', heading: 'PAGES', items: KEYS_PAGES };
  }
}

export interface NavRailProps {
  activeTab: StudioTab;
  onSelectTab: (tab: StudioTab) => void;
  collapsed: boolean;
  onToggleCollapse: () => void;
  mobileOpen: boolean;
  onCloseMobile: () => void;
  boardFinish: BoardFinishId;
  mode: string;
  sidebarStatusText: string;
  sidebarStatusTone: StatusTone;
  pinnedCustomVersion: string;
  fwNeedsAttention: boolean;
  dirtyTabs: ReadonlySet<StudioDirtyTab>;
}

export function NavRail({
  activeTab,
  onSelectTab,
  collapsed,
  onToggleCollapse,
  mobileOpen,
  onCloseMobile,
  boardFinish,
  mode,
  sidebarStatusText,
  sidebarStatusTone,
  pinnedCustomVersion,
  fwNeedsAttention,
  dirtyTabs,
}: NavRailProps) {
  const activePillar = pillarForTab(activeTab);
  const { title, heading, items } = panelMetaForPillar(activePillar);
  const showTier2 = items.length > 1;

  const onCloseMobileRef = useRef(onCloseMobile);
  onCloseMobileRef.current = onCloseMobile;

  useEffect(() => {
    if (!mobileOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onCloseMobileRef.current();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [mobileOpen]);

  const railPillars: readonly {
    id: RailPillar;
    label: string;
    icon: IconName;
    target: StudioTab;
    dot?: boolean;
  }[] = [
    { id: 'keys', label: 'Keys', icon: 'keyboard', target: 'quick' },
    {
      id: 'firmware',
      label: 'Firmware',
      icon: 'backup',
      target: 'firmware',
      dot: fwNeedsAttention,
    },
    {
      id: 'setup',
      label: 'Setup',
      icon: 'settings',
      target: 'settings',
      dot: dirtyTabs.has('settings'),
    },
    { id: 'help', label: 'Help', icon: 'help', target: 'help' },
  ];

  const statusDotColor =
    sidebarStatusTone === 'ok'
      ? 'bg-ok'
      : sidebarStatusTone === 'warn'
      ? 'bg-warn'
      : 'bg-bad';

  const selectMobileTab = (tab: StudioTab) => {
    onSelectTab(tab);
    onCloseMobile();
  };

  const renderMobileNavRow = (
    item: NavEntry,
    options?: { muted?: boolean; attentionDot?: boolean },
  ) => {
    const active = activeTab === item.id;
    const dirty = item.dirtyKey ? dirtyTabs.has(item.dirtyKey) : false;
    return (
      <button
        key={item.id}
        type="button"
        onClick={() => selectMobileTab(item.id)}
        className={`flex h-9 w-full items-center gap-2.5 rounded-lg border px-2.5 text-left text-[13px] transition-colors cursor-pointer ${
          active
            ? 'border-[#252C3A] bg-[#181D27] font-semibold text-ink'
            : 'border-transparent text-body hover:bg-[#151921] hover:text-ink'
        } ${options?.muted ? 'opacity-60' : ''}`}
      >
        <Icon
          name={item.icon}
          size={16}
          className={active ? 'text-accent' : 'text-muted'}
        />
        <span className="flex-1 truncate">{item.label}</span>
        {dirty && (
          <span
            className="h-1.5 w-1.5 shrink-0 rounded-full bg-accent"
            title="Unsaved draft change"
          />
        )}
        {!dirty && options?.attentionDot && (
          <span
            className="h-1.5 w-1.5 shrink-0 rounded-full bg-warn"
            title="Firmware action available"
          />
        )}
      </button>
    );
  };

  return (
    <>
      {/* Desktop & Tablet Left Navigation (hidden below md) */}
      <div className="hidden md:flex h-full shrink-0 select-none">
        {/* Tier 1: Far-left narrow 56px Icon Rail (#0A0C10) */}
        <nav
          aria-label="Primary sections"
          className="flex w-[56px] shrink-0 flex-col items-center gap-1.5 border-r border-line-subtle bg-rail py-3"
        >
          {/* Crisp accent-bordered [L] mark */}
          <button
            type="button"
            onClick={() => onSelectTab('quick')}
            title="Leiifa60 HE Studio"
            className="mb-3 flex h-[34px] w-[34px] items-center justify-center rounded-lg border border-line bg-panel hover:border-accent/60 transition-colors cursor-pointer"
          >
            <Icon name="leiifa-mark" size={20} className="text-accent" />
          </button>

          {railPillars.map((p) => {
            const active = activePillar === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => onSelectTab(p.target)}
                title={p.label}
                className={`relative flex w-[46px] flex-col items-center justify-center gap-1 rounded-lg border py-1.5 text-[10px] transition-colors cursor-pointer ${
                  active
                    ? 'border-line bg-panel-hi font-semibold text-ink'
                    : 'border-transparent text-muted hover:bg-panel hover:text-ink font-medium'
                }`}
              >
                <Icon
                  name={p.icon}
                  size={17}
                  className={active ? 'text-accent' : 'text-muted'}
                />
                <span className="leading-none whitespace-nowrap">{p.label}</span>
                {p.dot && !active && (
                  <span className="absolute top-1 right-1 h-1.5 w-1.5 rounded-full bg-warn" />
                )}
              </button>
            );
          })}
        </nav>

        {/* Tier 2: Collapsible Secondary Panel (auto-hidden when pillar has <= 1 item) */}
        {showTier2 && (
          <aside
            aria-label="Section pages"
            className={`flex h-full shrink-0 flex-col border-r border-line-subtle bg-[#0F1218] transition-[width] duration-150 ${
              collapsed ? 'w-[60px] items-center py-3' : 'w-[224px] p-3'
            }`}
          >
            {collapsed ? (
              <>
                <button
                  type="button"
                  onClick={onToggleCollapse}
                  title="Expand sidebar"
                  aria-label="Expand sidebar"
                  className="flex h-7 w-7 items-center justify-center rounded-md text-muted hover:bg-[#181D27] hover:text-ink cursor-pointer"
                >
                  <Icon name="sidebar-expand" size={17} />
                </button>

                <button
                  type="button"
                  onClick={() => onSelectTab('firmware')}
                  title={`MAD60 HE V2 · ${sidebarStatusText}`}
                  className="relative my-3 flex h-9 w-10 items-center justify-center rounded-lg border border-[#222836] bg-[#141821] cursor-pointer hover:border-accent/60"
                >
                  <MiniKeyboard finish={boardFinish} />
                  <span
                    className={`absolute top-1 right-1 h-1.5 w-1.5 rounded-full ${statusDotColor}`}
                  />
                </button>

                <div className="flex flex-1 flex-col items-center gap-1 overflow-y-auto w-full px-1.5">
                  {items.map((item) => {
                    const active = activeTab === item.id;
                    const dirty = item.dirtyKey ? dirtyTabs.has(item.dirtyKey) : false;
                    const mutedOffCustom = mode !== 'custom' && activePillar === 'keys';
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => onSelectTab(item.id)}
                        title={item.label}
                        className={`relative flex h-9 w-10 items-center justify-center rounded-lg border transition-colors cursor-pointer ${
                          active
                            ? 'border-[#252C3A] bg-[#181D27] text-accent'
                            : 'border-transparent text-muted hover:bg-panel hover:text-ink'
                        } ${mutedOffCustom ? 'opacity-60' : ''}`}
                      >
                        <Icon name={item.icon} size={17} />
                        {dirty && (
                          <span className="absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full bg-accent" />
                        )}
                      </button>
                    );
                  })}
                </div>

                <div className="pt-2 font-mono text-[10px] text-faint">
                  {pinnedCustomVersion}
                </div>
              </>
            ) : (
              <>
                {/* Panel Header */}
                <div className="flex items-center justify-between gap-2 pl-1 pb-3">
                  <span className="font-display text-[13.5px] font-semibold tracking-[-0.01em] text-ink whitespace-nowrap">
                    {title}
                  </span>
                  <button
                    type="button"
                    onClick={onToggleCollapse}
                    title="Collapse sidebar"
                    aria-label="Collapse sidebar"
                    className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-muted hover:bg-[#181D27] hover:text-ink cursor-pointer"
                  >
                    <Icon name="sidebar-collapse" size={16} />
                  </button>
                </div>

                {/* Compact Hardware Badge Card */}
                <div className="flex flex-col gap-2.5 rounded-lg border border-[#222836] bg-[#141821] p-3">
                  <div className="flex items-center gap-2.5">
                    <MiniKeyboard finish={boardFinish} />
                    <div className="min-w-0">
                      <div className="text-[13px] font-semibold text-ink leading-tight whitespace-nowrap">
                        MAD60 HE V2
                      </div>
                      <div className="mt-0.5 text-[11px] text-muted leading-tight whitespace-nowrap">
                        60% Hall Effect
                      </div>
                    </div>
                  </div>
                  <div>
                    <StatusPill
                      tone={sidebarStatusTone}
                      onClick={() => onSelectTab('firmware')}
                      title="Open Firmware Hub"
                    >
                      {sidebarStatusText}
                    </StatusPill>
                  </div>
                </div>

                {/* Section Micro-Label */}
                <div className="px-2 pt-4 pb-1.5 text-[10px] font-semibold uppercase tracking-[0.09em] text-muted">
                  {heading}
                </div>

                {/* Page Rows */}
                <div className="flex flex-1 flex-col gap-0.5 overflow-y-auto">
                  {items.map((item) => {
                    const active = activeTab === item.id;
                    const dirty = item.dirtyKey ? dirtyTabs.has(item.dirtyKey) : false;
                    const mutedOffCustom = mode !== 'custom' && activePillar === 'keys';

                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => onSelectTab(item.id)}
                        className={`flex h-[36px] w-full items-center gap-2.5 rounded-lg border px-2.5 text-left text-[13px] transition-colors cursor-pointer ${
                          active
                            ? 'border-[#252C3A] bg-[#181D27] font-semibold text-ink'
                            : 'border-transparent text-body hover:bg-panel hover:text-ink'
                        } ${mutedOffCustom ? 'opacity-60' : ''}`}
                      >
                        <Icon
                          name={item.icon}
                          size={16}
                          className={active ? 'text-accent' : 'text-muted'}
                        />
                        <span className="flex-1 truncate">{item.label}</span>
                        {dirty && (
                          <span
                            className="h-1.5 w-1.5 shrink-0 rounded-full bg-accent"
                            title="Unsaved draft change"
                          />
                        )}
                      </button>
                    );
                  })}
                </div>

                {/* Footer */}
                <div className="mt-2 flex flex-col gap-2 border-t border-line-subtle pt-3">
                  <span className="font-mono text-[11px] text-faint">
                    Leiifa60 HE · {pinnedCustomVersion}
                  </span>
                  <div className="flex items-center gap-2">
                  <a
                    href="https://ko-fi.com/leiifa"
                    target="_blank"
                    rel="noopener noreferrer"
                    title="Support Leiifa on Ko-fi"
                    className="inline-flex shrink-0 items-center gap-1 rounded-md border border-line-subtle bg-panel px-2 py-0.5 text-[11px] font-medium text-body transition-colors hover:border-accent/60 hover:text-accent"
                  >
                    <svg viewBox="0 0 16 16" className="h-3 w-3 shrink-0" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <path d="M2.5 5.5h8.5v4a3.5 3.5 0 0 1-3.5 3.5H6a3.5 3.5 0 0 1-3.5-3.5v-4Z" />
                      <path d="M11 6.5h1.25a1.75 1.75 0 0 1 0 3.5H11" />
                    </svg>
                    Ko-fi
                  </a>
                  <a
                    href="https://github.com/Leiifa/Leiifa60-HE"
                    target="_blank"
                    rel="noopener noreferrer"
                    title="Leiifa60 HE on GitHub"
                    className="inline-flex shrink-0 items-center gap-1 rounded-md border border-line-subtle bg-panel px-2 py-0.5 text-[11px] font-medium text-body transition-colors hover:border-accent/60 hover:text-accent"
                  >
                    <svg viewBox="0 0 16 16" className="h-3 w-3 shrink-0" fill="currentColor" aria-hidden="true">
                      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.6 7.6 0 0 1 4 0c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
                    </svg>
                    GitHub
                  </a>
                  </div>
                </div>
              </>
            )}
          </aside>
        )}
      </div>

      {/* Mobile Slide-Over Navigation Drawer (< 768px) */}
      {mobileOpen && (
        <div
          className="fixed inset-0 z-50 flex md:hidden select-none"
          role="dialog"
          aria-modal="true"
          aria-label="Navigation menu"
        >
          <div
            className="fixed inset-0 bg-black/70 backdrop-blur-[2px]"
            onClick={onCloseMobile}
            aria-hidden="true"
          />
          <aside className="relative z-10 flex h-full w-[290px] max-w-[85vw] flex-col border-r border-line bg-[#0F1218] p-3.5 shadow-2xl">
            <div className="flex items-center justify-between gap-2 pb-3">
              <div className="flex items-center gap-2.5">
                <span className="flex h-8 w-8 items-center justify-center rounded-lg border border-line bg-panel">
                  <Icon name="leiifa-mark" size={18} className="text-accent" />
                </span>
                <span className="font-display text-[14px] font-semibold text-ink">
                  Leiifa60 HE
                </span>
              </div>
              <button
                type="button"
                onClick={onCloseMobile}
                aria-label="Close navigation menu"
                className="flex h-8 w-8 items-center justify-center rounded-lg text-muted hover:bg-panel-hi hover:text-ink cursor-pointer"
              >
                <Icon name="close" size={15} />
              </button>
            </div>

            <div className="flex flex-col gap-2.5 rounded-lg border border-[#222836] bg-[#141821] p-3">
              <div className="flex items-center gap-2.5">
                <MiniKeyboard finish={boardFinish} />
                <div className="min-w-0">
                  <div className="text-[13px] font-semibold text-ink leading-tight">
                    MAD60 HE V2
                  </div>
                  <div className="mt-0.5 text-[11px] text-muted leading-tight">
                    60% Hall Effect
                  </div>
                </div>
              </div>
              <div>
                <StatusPill
                  tone={sidebarStatusTone}
                  onClick={() => selectMobileTab('firmware')}
                  title="Open Firmware Hub"
                >
                  {sidebarStatusText}
                </StatusPill>
              </div>
            </div>

            <div className="mt-3 flex-1 overflow-y-auto pr-0.5 flex flex-col gap-3">
              <div>
                <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-[0.09em] text-muted">
                  Keyboard Configuration
                </div>
                <div className="flex flex-col gap-0.5">
                  {KEYS_PAGES.map((item) =>
                    renderMobileNavRow(item, { muted: mode !== 'custom' }),
                  )}
                </div>
              </div>

              <div>
                <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-[0.09em] text-muted">
                  Firmware & System
                </div>
                <div className="flex flex-col gap-0.5">
                  {FIRMWARE_PAGES.map((item) =>
                    renderMobileNavRow(item, { attentionDot: fwNeedsAttention }),
                  )}
                  {SETUP_PAGES.map((item) => renderMobileNavRow(item))}
                  {HELP_PAGES.map((item) => renderMobileNavRow(item))}
                </div>
              </div>
            </div>

            <div className="mt-2 flex flex-col gap-2 border-t border-line-subtle pt-2.5">
              <span className="font-mono text-[11px] text-faint">
                Leiifa60 HE · {pinnedCustomVersion}
              </span>
              <div className="flex items-center gap-2">
              <a
                href="https://ko-fi.com/leiifa"
                target="_blank"
                rel="noopener noreferrer"
                title="Support Leiifa on Ko-fi"
                className="inline-flex shrink-0 items-center gap-1 rounded-md border border-line-subtle bg-panel px-2 py-0.5 text-[11px] font-medium text-body transition-colors hover:border-accent/60 hover:text-accent"
              >
                <svg viewBox="0 0 16 16" className="h-3 w-3 shrink-0" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M2.5 5.5h8.5v4a3.5 3.5 0 0 1-3.5 3.5H6a3.5 3.5 0 0 1-3.5-3.5v-4Z" />
                  <path d="M11 6.5h1.25a1.75 1.75 0 0 1 0 3.5H11" />
                </svg>
                Ko-fi
              </a>
              <a
                href="https://github.com/Leiifa/Leiifa60-HE"
                target="_blank"
                rel="noopener noreferrer"
                title="Leiifa60 HE on GitHub"
                className="inline-flex shrink-0 items-center gap-1 rounded-md border border-line-subtle bg-panel px-2 py-0.5 text-[11px] font-medium text-body transition-colors hover:border-accent/60 hover:text-accent"
              >
                <svg viewBox="0 0 16 16" className="h-3 w-3 shrink-0" fill="currentColor" aria-hidden="true">
                  <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.6 7.6 0 0 1 4 0c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
                </svg>
                GitHub
              </a>
              </div>
            </div>
          </aside>
        </div>
      )}
    </>
  );
}
