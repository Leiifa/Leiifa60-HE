import { LINUX_UDEV_RULE } from '@/hid';
import { StudioProvider, useStudio } from '@/state/studioStore';
import { LandingView } from '@/components/LandingView';
import { StudioShell } from '@/components/StudioShell';
import { UdevModal } from '@/components/UdevModal';
import { ToastStack } from '@/components/ui';

function AppRoot() {
  const {
    source,
    connecting,
    connectionError,
    boardFinish,
    setBoardFinish,
    accentHex,
    udevModalOpen,
    setUdevModalOpen,
    toasts,
    dismissToast,
    connectWebHid,
    enterDemoMode,
  } = useStudio();

  return (
    <>
      {source === 'disconnected' ? (
        <>
          <LandingView
            connecting={connecting}
            errorMessage={connectionError}
            boardFinish={boardFinish}
            onChangeBoardFinish={setBoardFinish}
            accentHex={accentHex}
            onConnect={() => void connectWebHid()}
            onEnterDemo={enterDemoMode}
            onOpenUdevHelp={() => setUdevModalOpen(true)}
          />
          <ToastStack toasts={toasts} onDismiss={dismissToast} />
        </>
      ) : (
        <StudioShell />
      )}

      <UdevModal
        open={udevModalOpen}
        onClose={() => setUdevModalOpen(false)}
        udevRule={LINUX_UDEV_RULE}
      />
    </>
  );
}

export function App() {
  return (
    <StudioProvider>
      <AppRoot />
    </StudioProvider>
  );
}

export default App;
