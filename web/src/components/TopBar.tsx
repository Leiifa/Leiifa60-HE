import { useEffect, useRef, useState } from 'react';
import type { ConnectableMode, DeviceMode } from '@/hid';
import {
  PROFILE_ICON_CATALOG,
  normalizeProfileIcon,
  resolveProfileIconGlyph,
} from '@/theme/tokens';
import { Icon } from './Icon';
import { Button, StatusPill, type StatusTone } from './ui';

const PROFILE_GLOW = ['#6366F1', '#38BDF8', '#34D399', '#C084FC'] as const;

export interface TopBarProps {
  pageTitle: string;
  mode: DeviceMode;
  isDemo: boolean;
  activeProfile: number | null;
  profileNicknames: readonly [string, string, string, string];
  profileIcons: readonly [string, string, string, string];
  onSwitchProfile: (profileIdx: number) => void;
  onDuplicateProfile: (dst: number, src: number) => void;
  onResetProfile: (profileIdx: number) => void;
  onUpdateProfileMeta: (
    profileIdx: number,
    patch: { nickname?: string; icon?: string },
  ) => void;
  fwPillText: string;
  fwPillCompactText?: string;
  fwPillTone: StatusTone;
  onJumpToFirmware: () => void;
  onJumpToSettings: () => void;
  onSwitchDemoMode: (mode: ConnectableMode) => void;
  onConnectHardware: () => void;
  onDisconnect: () => void;
  onOpenMobileNav: () => void;
  isDirty: boolean;
}

const DEMO_MODES: readonly { value: ConnectableMode; label: string }[] = [
  { value: 'custom', label: 'LeiifaMLv2' },
  { value: 'stock', label: 'Stock HE 1.01' },
  { value: 'bootloader', label: 'Recovery' },
];

export function TopBar({
  pageTitle,
  mode,
  isDemo,
  activeProfile,
  profileNicknames,
  profileIcons,
  onSwitchProfile,
  onDuplicateProfile,
  onResetProfile,
  onUpdateProfileMeta,
  fwPillText,
  fwPillCompactText,
  fwPillTone,
  onJumpToFirmware,
  onJumpToSettings,
  onSwitchDemoMode,
  onConnectHardware,
  onDisconnect,
  onOpenMobileNav,
  isDirty,
}: TopBarProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [manageExpanded, setManageExpanded] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState('');
  const [confirmAction, setConfirmAction] = useState<string | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
        setManageExpanded(false);
        setRenaming(false);
        setConfirmAction(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuOpen(false);
        setManageExpanded(false);
        setRenaming(false);
        setConfirmAction(null);
      }
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  // Auto-disarm pending 2-click confirmations after 3.5s or when draft becomes clean
  useEffect(() => {
    if (!isDirty) {
      setConfirmAction((prev) =>
        prev && (prev === 'disconnect' || prev.startsWith('demo-') || prev.startsWith('sw-'))
          ? null
          : prev,
      );
    }
  }, [isDirty]);

  useEffect(() => {
    if (!confirmAction) return;
    const timer = window.setTimeout(() => setConfirmAction(null), 3500);
    return () => window.clearTimeout(timer);
  }, [confirmAction]);

  const showCustomControls = mode === 'custom' && activeProfile !== null;
  const curProf = activeProfile ?? 0;
  const curName = profileNicknames[curProf] || `Profile ${curProf + 1}`;
  const curIcon = resolveProfileIconGlyph(profileIcons[curProf]);
  const curIconId = normalizeProfileIcon(profileIcons[curProf]);
  const curGlow = PROFILE_GLOW[curProf % 4];
  const currentDemoMode: ConnectableMode =
    mode === 'stock' || mode === 'bootloader' ? mode : 'custom';

  const commitRename = () => {
    const trimmed = renameDraft.trim();
    if (trimmed) {
      onUpdateProfileMeta(curProf, { nickname: trimmed });
    }
    setRenaming(false);
  };

  const disconnectArmed = confirmAction === 'disconnect';

  const handleDisconnectClick = () => {
    if (isDirty && !disconnectArmed) {
      setConfirmAction('disconnect');
      return;
    }
    setConfirmAction(null);
    onDisconnect();
  };

  return (
    <header className="flex h-[52px] shrink-0 items-center justify-between gap-2 sm:gap-4 border-b border-line-subtle bg-bg px-3 sm:px-5">
      {/* Left: Mobile Menu Trigger + Profile Dropdown + / + Page Title */}
      <div className="flex items-center gap-2 sm:gap-2.5 min-w-0 flex-1">
        <button
          type="button"
          onClick={onOpenMobileNav}
          aria-label="Open navigation menu"
          title="Open navigation menu"
          className="flex md:hidden h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-line bg-chrome text-ink hover:border-[#343E52] hover:bg-panel-hi cursor-pointer"
        >
          <svg
            width="16"
            height="16"
            viewBox="0 0 16 16"
            fill="none"
            aria-hidden="true"
          >
            <path
              d="M2.5 4h11M2.5 8h11M2.5 12h11"
              stroke="currentColor"
              strokeWidth="1.75"
              strokeLinecap="round"
            />
          </svg>
        </button>

        {showCustomControls && (
          <div ref={menuRef} className="relative flex items-center gap-2 shrink-0">
            {/* Circular accent-ringed profile avatar (desktop/tablet) */}
            <button
              type="button"
              onClick={() => {
                setMenuOpen((o) => !o);
                setManageExpanded(false);
                setConfirmAction(null);
              }}
              title="Manage onboard profiles (P1-P4)"
              aria-label={`Active profile: ${curName} (P${curProf + 1})`}
              className="hidden sm:flex h-7 w-7 shrink-0 items-center justify-center rounded-full border-2 bg-chrome cursor-pointer transition-transform hover:scale-105"
              style={{ borderColor: curGlow }}
            >
              <Icon name={curIcon} size={13} className="text-ink" />
            </button>

            {/* Interactive Profile [P1] Dropdown Trigger or Inline Rename */}
            {renaming ? (
              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  autoFocus
                  maxLength={22}
                  value={renameDraft}
                  onChange={(e) => setRenameDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') commitRename();
                    if (e.key === 'Escape') setRenaming(false);
                  }}
                  aria-label="Rename active profile"
                  className="h-8 w-[124px] sm:w-[156px] rounded-md border border-accent bg-field px-2.5 text-[13px] font-semibold text-ink focus:outline-none focus:border-accent focus-visible:ring-1 focus-visible:ring-accent"
                />
                <Button size="sm" variant="primary" onClick={commitRename}>
                  Save
                </Button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => {
                  setMenuOpen((o) => !o);
                  setManageExpanded(false);
                  setConfirmAction(null);
                }}
                className={`inline-flex h-8 items-center gap-1.5 sm:gap-2 rounded-lg border px-2 sm:px-2.5 text-[13px] transition-colors cursor-pointer ${
                  menuOpen
                    ? 'border-accent bg-[#181D27] text-ink'
                    : 'border-[#232938] bg-chrome text-ink hover:border-[#343E52] hover:bg-[#171C26]'
                }`}
              >
                <Icon name={curIcon} size={13} className="text-ink sm:hidden shrink-0" />
                <span className="hidden sm:inline font-semibold max-w-[130px] truncate">
                  {curName}
                </span>
                <span className="rounded bg-panel-hi px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-body">
                  P{curProf + 1}
                </span>
                <Icon
                  name={menuOpen ? 'chev-up' : 'chev-down'}
                  size={13}
                  className="text-muted shrink-0"
                />
              </button>
            )}

            {/* Slim Profile Switcher & Rename Popover */}
            {menuOpen && (
              <div className="absolute left-0 top-10 z-50 w-[264px] max-w-[calc(100vw-1.5rem)] rounded-xl border border-line bg-panel p-2.5 shadow-[0_14px_34px_rgba(0,0,0,0.6)] flex flex-col gap-2">
                <div className="flex items-center justify-between px-1.5">
                  <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
                    Profiles
                  </span>
                  <span className="text-[10.5px] text-faint">
                    4 onboard slots
                  </span>
                </div>

                {/* P1-P4 fast switch rows */}
                <div className="flex flex-col gap-0.5">
                  {[0, 1, 2, 3].map((p) => {
                    const active = p === curProf;
                    const swKey = `sw-${p}`;
                    const armed = confirmAction === swKey;
                    const glow = PROFILE_GLOW[p];
                    const name = profileNicknames[p] || `Profile ${p + 1}`;
                    return (
                      <button
                        key={p}
                        type="button"
                        onClick={() => {
                          if (active) {
                            setMenuOpen(false);
                            return;
                          }
                          if (isDirty && !armed) {
                            setConfirmAction(swKey);
                            return;
                          }
                          setConfirmAction(null);
                          setMenuOpen(false);
                          onSwitchProfile(p);
                        }}
                        className={`flex h-9 w-full items-center gap-2.5 rounded-lg border px-2 text-left text-[12.5px] transition-colors cursor-pointer ${
                          armed
                            ? 'border-warn-border bg-warn-bg text-warn font-semibold'
                            : active
                            ? 'border-line bg-panel-hi text-ink font-semibold'
                            : 'border-transparent text-body hover:bg-[#1A202B] hover:text-ink'
                        }`}
                      >
                        <span
                          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full border bg-field"
                          style={{ borderColor: active ? glow : '#272D3A' }}
                        >
                          <Icon
                            name={resolveProfileIconGlyph(profileIcons[p])}
                            size={12}
                            className={active ? 'text-ink' : 'text-muted'}
                          />
                        </span>
                        <span className="flex-1 truncate">
                          {armed ? `Discard & switch to P${p + 1}?` : name}
                        </span>
                        {!armed && (
                          <span className="rounded bg-field px-1.5 py-0.5 font-mono text-[10px] text-muted">
                            P{p + 1}
                          </span>
                        )}
                        {active && !armed && (
                          <Icon name="check" size={13} className="text-accent" />
                        )}
                      </button>
                    );
                  })}
                </div>

                {/* Primary Profile Actions: Rename + Jump to Settings + Collapsible Quick Manage */}
                <div className="border-t border-line-subtle pt-1.5 flex flex-col gap-0.5">
                  <button
                    type="button"
                    onClick={() => {
                      setRenameDraft(curName);
                      setRenaming(true);
                      setMenuOpen(false);
                      setManageExpanded(false);
                    }}
                    className="flex h-8 w-full items-center justify-between rounded-md px-2 text-left text-[12.5px] text-body hover:bg-panel-hi hover:text-ink cursor-pointer"
                  >
                    <span>Rename active profile</span>
                    <span className="font-mono text-[10.5px] text-faint">P{curProf + 1}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => {
                      setMenuOpen(false);
                      setManageExpanded(false);
                      setConfirmAction(null);
                      onJumpToSettings();
                    }}
                    className="flex h-8 w-full items-center justify-between rounded-md px-2 text-left text-[12.5px] text-body hover:bg-panel-hi hover:text-ink cursor-pointer"
                  >
                    <span>Manage icons & profiles...</span>
                    <Icon name="settings" size={13} className="text-muted" />
                  </button>

                  <button
                    type="button"
                    aria-expanded={manageExpanded}
                    onClick={() => setManageExpanded((v) => !v)}
                    className="flex h-8 w-full items-center justify-between rounded-md px-2 text-left text-[12px] text-muted hover:bg-panel-hi hover:text-ink cursor-pointer"
                  >
                    <span>Manage slot (icon, copy, reset)</span>
                    <Icon
                      name={manageExpanded ? 'chev-up' : 'chev-down'}
                      size={12}
                      className="text-muted"
                    />
                  </button>
                </div>

                {manageExpanded && (
                  <div className="border-t border-line-subtle pt-2 flex flex-col gap-2 px-1">
                    <div>
                      <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
                        P{curProf + 1} Icon
                      </div>
                      <div className="flex items-center gap-1">
                        {PROFILE_ICON_CATALOG.map((opt) => {
                          const on = curIconId === opt.id;
                          return (
                            <button
                              key={opt.id}
                              type="button"
                              title={opt.label}
                              aria-label={`Set P${curProf + 1} icon to ${opt.label}`}
                              onClick={() =>
                                onUpdateProfileMeta(curProf, { icon: opt.id })
                              }
                              className={`flex h-7 flex-1 items-center justify-center rounded-md border cursor-pointer transition-colors ${
                                on
                                  ? 'border-accent bg-accent text-on-accent'
                                  : 'border-[#222836] bg-field text-muted hover:text-ink'
                              }`}
                            >
                              <Icon name={opt.icon} size={13} />
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    <div>
                      <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
                        Duplicate P{curProf + 1} to
                      </div>
                      <div className="flex items-center gap-1.5">
                        {[0, 1, 2, 3]
                          .filter((d) => d !== curProf)
                          .map((dst) => {
                            const dupKey = `dup-${dst}`;
                            const armed = confirmAction === dupKey;
                            return (
                              <button
                                key={dst}
                                type="button"
                                onClick={() => {
                                  if (!armed) {
                                    setConfirmAction(dupKey);
                                    return;
                                  }
                                  setConfirmAction(null);
                                  setMenuOpen(false);
                                  setManageExpanded(false);
                                  onDuplicateProfile(dst, curProf);
                                }}
                                className={`flex h-7 flex-1 items-center justify-center gap-1.5 rounded-md border font-mono text-[11px] cursor-pointer transition-colors ${
                                  armed
                                    ? 'border-warn-border bg-warn-bg text-warn font-bold'
                                    : 'border-[#222836] bg-field text-body hover:bg-panel-hi hover:text-ink'
                                }`}
                              >
                                {!armed && (
                                  <span
                                    className="h-1.5 w-1.5 rounded-full"
                                    style={{ backgroundColor: PROFILE_GLOW[dst] }}
                                  />
                                )}
                                <span>{armed ? `Copy to P${dst + 1}?` : `P${dst + 1}`}</span>
                              </button>
                            );
                          })}
                      </div>
                    </div>

                    <button
                      type="button"
                      onClick={() => {
                        if (confirmAction !== 'rst') {
                          setConfirmAction('rst');
                          return;
                        }
                        setConfirmAction(null);
                        setMenuOpen(false);
                        setManageExpanded(false);
                        onResetProfile(curProf);
                      }}
                      className={`flex h-8 w-full items-center rounded-md px-2 text-left text-[12.5px] cursor-pointer ${
                        confirmAction === 'rst'
                          ? 'bg-bad-bg text-bad font-semibold'
                          : 'text-bad hover:bg-bad-bg/60'
                      }`}
                    >
                      {confirmAction === 'rst'
                        ? 'Click again to confirm reset'
                        : `Reset P${curProf + 1} to defaults`}
                    </button>
                  </div>
                )}
              </div>
            )}

            <span
              className="hidden sm:inline text-[#3A4356] select-none shrink-0"
              aria-hidden="true"
            >
              /
            </span>
          </div>
        )}

        <h1 className="font-display text-[13px] sm:text-[13.5px] font-medium text-muted truncate min-w-0">
          {pageTitle}
        </h1>
      </div>

      {/* Right: Demo Switcher (lg+) + Live Firmware Pill + Connect / Exit */}
      <div className="flex items-center gap-1.5 sm:gap-2 shrink-0">
        {isDemo && (
          <div className="hidden lg:inline-flex items-center rounded-lg border border-line-subtle bg-chrome p-0.5 mr-1">
            <span className="px-2 text-[10px] font-semibold uppercase tracking-[0.06em] text-muted select-none">
              Demo
            </span>
            {DEMO_MODES.map((opt) => {
              const active = currentDemoMode === opt.value;
              const swKey = `demo-${opt.value}`;
              const armed = confirmAction === swKey;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => {
                    if (active) return;
                    if (isDirty && !armed) {
                      setConfirmAction(swKey);
                      return;
                    }
                    setConfirmAction(null);
                    onSwitchDemoMode(opt.value);
                  }}
                  className={`rounded-md px-2 py-0.5 text-[11.5px] font-medium transition-colors cursor-pointer whitespace-nowrap ${
                    armed
                      ? 'bg-warn-bg text-warn font-semibold'
                      : active
                      ? 'bg-[#1D2330] text-ink'
                      : 'text-muted hover:text-ink'
                  }`}
                >
                  {armed ? 'Discard & switch?' : opt.label}
                </button>
              );
            })}
          </div>
        )}

        {fwPillTone !== 'ok' && (
          <StatusPill
            tone={fwPillTone}
            onClick={onJumpToFirmware}
            title="Open Firmware hub"
            className="px-2 sm:px-2.5 text-[11px] sm:text-[11.5px]"
          >
            {fwPillCompactText ? (
              <>
                <span className="sm:hidden">{fwPillCompactText}</span>
                <span className="hidden sm:inline">{fwPillText}</span>
              </>
            ) : (
              fwPillText
            )}
          </StatusPill>
        )}

        {isDemo ? (
          <div className="flex items-center gap-1 sm:gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              icon="keyboard"
              onClick={onConnectHardware}
              className="px-2 sm:px-2.5"
              title="Connect keyboard via WebHID"
            >
              <span className="sr-only sm:not-sr-only">Connect</span>
            </Button>
            <button
              type="button"
              onClick={handleDisconnectClick}
              className={`rounded-md px-1.5 py-1 text-[12px] transition-colors cursor-pointer whitespace-nowrap ${
                disconnectArmed
                  ? 'border border-warn-border bg-warn-bg text-warn font-semibold'
                  : 'text-muted hover:text-ink'
              }`}
            >
              {disconnectArmed ? 'Discard & exit?' : 'Exit'}
            </button>
          </div>
        ) : (
          <Button
            size="sm"
            variant={disconnectArmed ? 'danger' : 'ghost'}
            onClick={handleDisconnectClick}
          >
            {disconnectArmed ? 'Discard & disconnect?' : 'Disconnect'}
          </Button>
        )}
      </div>
    </header>
  );
}
