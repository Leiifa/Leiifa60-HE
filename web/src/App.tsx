import { Component, Suspense, lazy, type ErrorInfo, type ReactNode } from 'react';
import { LINUX_UDEV_RULE } from '@/hid';
import { StudioProvider, useStudio } from '@/state/studioStore';
import { LandingView } from '@/components/LandingView';
import { UdevModal } from '@/components/UdevModal';
import { ToastStack } from '@/components/ui';

const StudioShell = lazy(() =>
  import('@/components/StudioShell').then((m) => ({ default: m.StudioShell })),
);

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

class AppErrorBoundary extends Component<
  { children: ReactNode },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { hasError: false, errorMessage: '' };

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage:
        error instanceof Error ? error.message : 'An unexpected rendering error occurred.',
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error('Leiifa60 HE Web crashed:', error, info.componentStack);
  }

  handleReturnHome = () => {
    this.setState({ hasError: false, errorMessage: '' });
  };

  handleReload = () => {
    window.location.reload();
  };

  render() {
    if (this.state.hasError) {
      return (
        <div className="min-h-screen w-full bg-[#0D0F13] text-[#EEF1F7] flex items-center justify-center p-6">
          <div className="w-full max-w-[480px] rounded-xl border border-[#272E3D] bg-[#12161E] p-6 flex flex-col gap-4 shadow-2xl">
            <div className="flex flex-col gap-1.5">
              <h1 className="font-display text-[18px] font-bold text-[#EEF1F7]">
                Something went wrong
              </h1>
              <p className="text-[13px] leading-relaxed text-[#9AA3B5]">
                Leiifa60 HE Web hit an unexpected error. Your keyboard settings and firmware are
                safe. Nothing was written to onboard memory.
              </p>
            </div>
            {this.state.errorMessage && (
              <div className="rounded-lg border border-[#3A2328] bg-[#1A1114] px-3 py-2 font-mono text-[11.5px] text-[#FCA5A5] break-words">
                {this.state.errorMessage}
              </div>
            )}
            <div className="flex flex-wrap items-center justify-end gap-2.5 pt-1">
              <button
                type="button"
                onClick={this.handleReturnHome}
                className="h-9 rounded-lg border border-[#272E3D] bg-[#191E28] px-3.5 text-[12.5px] font-medium text-[#EEF1F7] hover:bg-[#222938] cursor-pointer"
              >
                Return home
              </button>
              <button
                type="button"
                onClick={this.handleReload}
                className="h-9 rounded-lg bg-[#F3D660] px-4 text-[12.5px] font-semibold text-[#0D0F13] hover:bg-[#F7E07E] cursor-pointer"
              >
                Reload app
              </button>
            </div>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

function StudioLoadingFallback() {
  return (
    <div className="flex h-screen w-screen items-center justify-center bg-[#0D0F13] text-muted text-[13px]">
      Loading Leiifa60 HE Web...
    </div>
  );
}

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
        <Suspense fallback={<StudioLoadingFallback />}>
          <StudioShell />
        </Suspense>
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
    <AppErrorBoundary>
      <StudioProvider>
        <AppRoot />
      </StudioProvider>
    </AppErrorBoundary>
  );
}

export default App;
