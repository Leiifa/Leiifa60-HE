import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { detectCustomReleaseVersion, type ConnectableMode } from '@/hid';
import { useStudio, type StudioTab } from '@/state/studioStore';
import { NavRail, STUDIO_NAV_ITEMS } from './NavRail';
import { TopBar } from './TopBar';
import { ChangeReviewModal } from './ChangeReviewModal';
import { QuickSettingsView } from './QuickSettingsView';
import { ActuationView } from './ActuationView';
import { SwitchesCalibrationView } from './SwitchesCalibrationView';
import { LightingView } from './LightingView';
import { RemapMacrosView } from './RemapMacrosView';
import { AdvancedKeysView } from './AdvancedKeysView';
import { GamepadView } from './GamepadView';
import { SettingsBackupView } from './SettingsBackupView';
import { HelpView } from './HelpView';
import { FirmwareHub } from './FirmwareHub';
import {
  Button,
  Card,
  CardTitle,
  InfoBox,
  SegmentedControl,
  ToastStack,
  type StatusTone,
} from './ui';

const CUSTOM_ONLY_TABS: ReadonlySet<StudioTab> = new Set([
  'quick',
  'actuation',
  'switches',
  'lighting',
  'remap',
  'advanced',
  'gamepad',
]);

export function StudioShell() {
  const {
    manifest,
    source,
    mode,
    draft,
    diff,
    isDirty,
    dirtyTabs,
    canUndo,
    canRedo,
    undo,
    redo,
    revert,
    reviewModalOpen,
    setReviewModalOpen,
    savingDraft,
    saveProgress,
    saveDraftToKeyboard,
    switchProfile,
    duplicateProfile,
    resetProfile,
    localPrefs,
    updateProfileMeta,
    activeTab,
    setActiveTab,
    boardFinish,
    sidebarCollapsed,
    setSidebarCollapsed,
    toasts,
    dismissToast,
    connectWebHid,
    disconnect,
    switchDemoMode,
  } = useStudio();

  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const [revertArmed, setRevertArmed] = useState(false);
  const [pendingDemoMode, setPendingDemoMode] = useState<ConnectableMode | null>(
    null,
  );
  const autoCollapsedTabletRef = useRef(false);

  // Auto-collapse Tier 2 panel in tablet range (768px–1023px)
  useLayoutEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return;
    }
    const mq = window.matchMedia('(min-width: 768px) and (max-width: 1023px)');
    const apply = (matches: boolean) => {
      if (matches) {
        autoCollapsedTabletRef.current = true;
        setSidebarCollapsed(true);
      } else if (autoCollapsedTabletRef.current) {
        autoCollapsedTabletRef.current = false;
        setSidebarCollapsed(false);
      }
    };
    apply(mq.matches);
    const onChange = (e: MediaQueryListEvent) => apply(e.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, [setSidebarCollapsed]);

  // Reset 2-click Revert confirmation after 3.5s or when draft becomes clean
  useEffect(() => {
    if (!isDirty) {
      setRevertArmed(false);
      setPendingDemoMode(null);
    }
  }, [isDirty]);

  useEffect(() => {
    if (!revertArmed) return;
    const timer = window.setTimeout(() => setRevertArmed(false), 3500);
    return () => window.clearTimeout(timer);
  }, [revertArmed]);

  useEffect(() => {
    if (!pendingDemoMode) return;
    const timer = window.setTimeout(() => setPendingDemoMode(null), 3500);
    return () => window.clearTimeout(timer);
  }, [pendingDemoMode]);

  const isDemo = source === 'demo';
  const isCustomLatest = Boolean(
    (draft && detectCustomReleaseVersion(draft).isLatestV209) ||
      draft?.versionString.toLowerCase() === manifest.custom.version.toLowerCase(),
  );

  let fwPillText = 'Firmware';
  let fwPillCompactText = 'Firmware';
  let fwPillTone: StatusTone = 'neutral';
  let fwNeedsAttention = false;
  let sidebarStatusText = 'Disconnected';
  let sidebarStatusTone: StatusTone = 'bad';

  if (mode === 'stock') {
    fwPillText = `Stock ${manifest.stock.version} · Upgrade`;
    fwPillCompactText = 'Stock';
    fwPillTone = 'warn';
    fwNeedsAttention = true;
    sidebarStatusText = `Stock HE ${manifest.stock.version}`;
    sidebarStatusTone = 'warn';
  } else if (mode === 'bootloader') {
    fwPillText = 'Bootloader';
    fwPillCompactText = 'Bootloader';
    fwPillTone = 'warn';
    fwNeedsAttention = true;
    sidebarStatusText = 'Bootloader mode';
    sidebarStatusTone = 'warn';
  } else if (mode === 'custom') {
    const ver = draft?.versionString ?? manifest.custom.version;
    const rate = draft?.options.highPollingRateEnabled ? '8 kHz' : '1 kHz';
    fwPillText = isCustomLatest ? `Custom ${ver}` : `Custom ${ver} · Update`;
    fwPillCompactText = ver;
    fwPillTone = isCustomLatest ? 'ok' : 'warn';
    fwNeedsAttention = !isCustomLatest;
    sidebarStatusText = `Custom · ${rate}`;
    sidebarStatusTone = 'ok';
  }

  const currentTabTitle =
    activeTab === 'firmware'
      ? 'Firmware Hub'
      : STUDIO_NAV_ITEMS.find((n) => n.id === activeTab)?.label ?? 'Quick Settings';

  const activeProfile = draft ? draft.profile : null;
  const activeProfileName =
    activeProfile !== null
      ? localPrefs.profileNicknames[activeProfile] || `Profile ${activeProfile + 1}`
      : 'Profile 1';

  const isCustomLocked = mode !== 'custom' && CUSTOM_ONLY_TABS.has(activeTab);

  const handleToggleCollapse = () => {
    autoCollapsedTabletRef.current = false;
    setSidebarCollapsed(!sidebarCollapsed);
  };

  const handleNarrowDemoChange = (nextMode: ConnectableMode) => {
    const current: ConnectableMode =
      mode === 'stock' || mode === 'bootloader' ? mode : 'custom';
    if (nextMode === current) return;
    if (isDirty) {
      setPendingDemoMode(nextMode);
      return;
    }
    setPendingDemoMode(null);
    switchDemoMode(nextMode);
  };

  const lockedTitle =
    mode === 'stock'
      ? 'Custom Firmware Required'
      : mode === 'bootloader'
      ? 'Keyboard in Bootloader Mode'
      : 'Custom Firmware Required';

  const lockedDescription =
    mode === 'stock'
      ? `Your keyboard is currently running Stock ${manifest.stock.version}. Upgrade to Leiifa60 HE Custom ${manifest.custom.version} to configure ${currentTabTitle} and unlock per-key Hall tuning.`
      : mode === 'bootloader'
      ? `Your keyboard is in recovery bootloader mode. Flash Leiifa60 HE Custom ${manifest.custom.version} in the Firmware Hub to unlock ${currentTabTitle}.`
      : `Connect a keyboard running Leiifa60 HE Custom ${manifest.custom.version} to configure ${currentTabTitle}.`;

  const closeMobileNav = useCallback(() => setMobileNavOpen(false), []);

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-bg text-ink">
      {/* Desktop Two-Tier Rail + Mobile Slide-Over Drawer */}
      <NavRail
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        collapsed={sidebarCollapsed}
        onToggleCollapse={handleToggleCollapse}
        mobileOpen={mobileNavOpen}
        onCloseMobile={closeMobileNav}
        boardFinish={boardFinish}
        mode={mode}
        sidebarStatusText={sidebarStatusText}
        sidebarStatusTone={sidebarStatusTone}
        pinnedCustomVersion={manifest.custom.version}
        fwNeedsAttention={fwNeedsAttention}
        dirtyTabs={dirtyTabs}
      />

      {/* Main Content Area */}
      <div className="relative flex min-w-0 flex-1 flex-col h-full">
        {/* Ultra-Calm 52px Top Bar */}
        <TopBar
          pageTitle={currentTabTitle}
          mode={mode}
          isDemo={isDemo}
          activeProfile={activeProfile}
          profileNicknames={localPrefs.profileNicknames}
          profileIcons={localPrefs.profileIcons}
          onSwitchProfile={(p) => void switchProfile(p)}
          onDuplicateProfile={(dst, src) => void duplicateProfile(dst, src)}
          onResetProfile={(p) => void resetProfile(p)}
          onUpdateProfileMeta={updateProfileMeta}
          fwPillText={fwPillText}
          fwPillCompactText={fwPillCompactText}
          fwPillTone={fwPillTone}
          onJumpToFirmware={() => setActiveTab('firmware')}
          onJumpToSettings={() => setActiveTab('settings')}
          onSwitchDemoMode={switchDemoMode}
          onConnectHardware={() => void connectWebHid()}
          onDisconnect={() => void disconnect()}
          onOpenMobileNav={() => setMobileNavOpen(true)}
          isDirty={isDirty}
        />

        {/* Compact Demo Mode Switcher strip on narrow viewports (< lg) */}
        {isDemo && (
          <div className="flex lg:hidden flex-wrap items-center justify-between gap-2 border-b border-line-subtle bg-[#0B0D11] px-4 sm:px-5 py-2">
            <span className="text-[11px] font-semibold uppercase tracking-[0.06em] text-muted">
              Demo
            </span>
            {pendingDemoMode ? (
              <div className="flex items-center gap-2">
                <Button
                  size="sm"
                  variant="danger"
                  onClick={() => {
                    const target = pendingDemoMode;
                    setPendingDemoMode(null);
                    switchDemoMode(target);
                  }}
                >
                  Discard & Switch?
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setPendingDemoMode(null)}
                >
                  Cancel
                </Button>
              </div>
            ) : (
              <SegmentedControl<ConnectableMode>
                value={
                  mode === 'stock' || mode === 'bootloader' ? mode : 'custom'
                }
                onChange={handleNarrowDemoChange}
                size="xs"
                options={[
                  { value: 'custom', label: 'Custom' },
                  { value: 'stock', label: 'Stock' },
                  { value: 'bootloader', label: 'Bootloader' },
                ]}
              />
            )}
          </div>
        )}

        {/* Scrollable Studio Canvas */}
        <main className="flex-1 overflow-y-auto">
          <div
            className={`mx-auto flex w-full max-w-[1160px] flex-col gap-5 px-4 sm:px-8 pt-5 ${
              mode === 'custom' && isDirty ? 'pb-28 sm:pb-24' : 'pb-10'
            }`}
          >
            {activeTab === 'firmware' && <FirmwareHub />}

            {isCustomLocked && (
              <Card highlight>
                <div className="flex flex-col gap-4">
                  <CardTitle
                    icon="backup"
                    subtitle={`${currentTabTitle} requires Leiifa60 HE Custom firmware (${manifest.custom.version}).`}
                  >
                    {lockedTitle}
                  </CardTitle>

                  <InfoBox tone="warn" icon="warning">
                    {lockedDescription}
                  </InfoBox>

                  <div className="flex flex-wrap items-center gap-2.5">
                    <Button
                      variant="primary"
                      icon="backup"
                      onClick={() => setActiveTab('firmware')}
                    >
                      Open Firmware Hub to Upgrade
                    </Button>
                    <Button
                      variant="secondary"
                      icon="settings"
                      onClick={() => setActiveTab('settings')}
                    >
                      General & Backups
                    </Button>
                  </div>
                </div>
              </Card>
            )}

            {!isCustomLocked && activeTab === 'quick' && <QuickSettingsView />}
            {!isCustomLocked && activeTab === 'actuation' && <ActuationView />}
            {!isCustomLocked && activeTab === 'switches' && (
              <SwitchesCalibrationView />
            )}
            {!isCustomLocked && activeTab === 'lighting' && <LightingView />}
            {!isCustomLocked && activeTab === 'remap' && <RemapMacrosView />}
            {!isCustomLocked && activeTab === 'advanced' && (
              <AdvancedKeysView />
            )}
            {!isCustomLocked && activeTab === 'gamepad' && <GamepadView />}
            {activeTab === 'settings' && <SettingsBackupView />}
            {activeTab === 'help' && <HelpView />}
          </div>
        </main>

        {/* Single Canonical Sticky Bottom Draft Action Bar */}
        {mode === 'custom' && isDirty && (
          <div className="shrink-0 border-t border-accent/35 bg-[#12161E] px-4 sm:px-8 py-2.5">
            <div className="mx-auto flex w-full max-w-[1160px] flex-wrap items-center justify-between gap-2.5 sm:gap-3">
              <div className="flex items-center gap-2.5 min-w-0">
                <span className="h-2 w-2 shrink-0 rounded-full bg-accent" />
                <span className="text-[13px] font-semibold text-ink whitespace-nowrap">
                  {diff.changeCount} unsaved{' '}
                  {diff.changeCount === 1 ? 'change' : 'changes'}
                </span>
                <span className="hidden md:inline text-[12px] text-muted truncate">
                  Review and confirm before writing to flash.
                </span>
              </div>

              <div className="flex flex-wrap items-center gap-1.5 sm:gap-2">
                <Button
                  size="sm"
                  variant="ghost"
                  icon="undo"
                  disabled={!canUndo || savingDraft}
                  onClick={undo}
                  title="Undo (Ctrl+Z)"
                >
                  Undo
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  icon="redo"
                  disabled={!canRedo || savingDraft}
                  onClick={redo}
                  title="Redo (Ctrl+Y)"
                >
                  Redo
                </Button>
                <Button
                  size="sm"
                  variant={revertArmed ? 'danger' : 'secondary'}
                  disabled={savingDraft}
                  onClick={() => {
                    if (!revertArmed) {
                      setRevertArmed(true);
                      return;
                    }
                    setRevertArmed(false);
                    revert();
                  }}
                >
                  {revertArmed ? 'Confirm Revert?' : 'Revert'}
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  icon="check"
                  disabled={savingDraft}
                  onClick={() => setReviewModalOpen(true)}
                >
                  {savingDraft
                    ? 'Writing…'
                    : `Review & Save (${diff.changeCount})`}
                </Button>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Plain-English Change Review Modal */}
      <ChangeReviewModal
        open={reviewModalOpen}
        changes={diff.changes}
        opCount={diff.ops.length}
        profileIndex={activeProfile ?? 0}
        profileName={activeProfileName}
        saving={savingDraft}
        progress={saveProgress}
        onClose={() => setReviewModalOpen(false)}
        onRevertAll={revert}
        onConfirmSave={saveDraftToKeyboard}
      />

      {/* Top-Right Compact Toast Stack */}
      <ToastStack toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}
