import { useEffect, useState } from 'react';
import { Button, CapsLabel, InfoBox, Modal } from './ui';
import { Icon } from './Icon';

const DEFAULT_UDEV_RULE =
  'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="373b", MODE="0666", TAG+="uaccess"';

const UDEV_INSTALL_CMD = `echo '${DEFAULT_UDEV_RULE}' | sudo tee /etc/udev/rules.d/99-mad60he.rules && sudo udevadm control --reload-rules && sudo udevadm trigger`;

export interface UdevModalProps {
  open: boolean;
  onClose: () => void;
  udevRule?: string;
}

export function UdevModal({
  open,
  onClose,
  udevRule = DEFAULT_UDEV_RULE,
}: UdevModalProps) {
  const [copiedRule, setCopiedRule] = useState(false);
  const [copiedCmd, setCopiedCmd] = useState(false);
  const [copyError, setCopyError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setCopiedRule(false);
      setCopiedCmd(false);
      setCopyError(null);
    }
  }, [open]);

  const installCmd = `echo '${udevRule}' | sudo tee /etc/udev/rules.d/99-mad60he.rules && sudo udevadm control --reload-rules && sudo udevadm trigger`;

  const copyText = async (text: string, which: 'rule' | 'cmd') => {
    setCopyError(null);
    try {
      if (!navigator.clipboard?.writeText) {
        throw new Error('Clipboard API unavailable');
      }
      await navigator.clipboard.writeText(text);
      if (which === 'rule') {
        setCopiedRule(true);
        setTimeout(() => setCopiedRule(false), 1800);
      } else {
        setCopiedCmd(true);
        setTimeout(() => setCopiedCmd(false), 1800);
      }
    } catch {
      setCopyError('Clipboard blocked. Select the command and press Ctrl+C.');
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Linux USB permissions"
      maxWidthClass="max-w-[600px]"
    >
      <div className="flex flex-col gap-4">
        <InfoBox tone="warn" icon="warning" title="Close other keyboard apps first">
          Before connecting or flashing, close{' '}
          <code className="font-mono text-ink">leiifa60-he.exe</code>,{' '}
          <code className="font-mono text-ink">madctl</code>, and any{' '}
          <code className="font-mono text-ink">hub.f.gg</code> browser tabs. Only one app can
          talk to MAD60 HE V2 at a time.
        </InfoBox>

        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between">
            <CapsLabel>Linux udev rule (VID 373B)</CapsLabel>
            <Button
              size="sm"
              variant="secondary"
              icon={copiedRule ? 'check' : 'doc'}
              onClick={() => copyText(udevRule, 'rule')}
            >
              {copiedRule ? 'Copied rule' : 'Copy rule'}
            </Button>
          </div>
          <pre className="overflow-x-auto rounded-lg border border-line bg-field px-3.5 py-2.5 font-mono text-[12px] text-ink select-all">
            {udevRule}
          </pre>
          <p className="text-[12px] text-muted">
            Save this rule to{' '}
            <code className="font-mono text-body">
              /etc/udev/rules.d/99-mad60he.rules
            </code>{' '}
            so Chromium can open MAD60 HE V2 in Stock HE 1.01, LeiifaMLv2, and recovery mode
            without root.
          </p>
        </div>

        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between">
            <CapsLabel>One-line terminal install</CapsLabel>
            <Button
              size="sm"
              variant="secondary"
              icon={copiedCmd ? 'check' : 'doc'}
              onClick={() => copyText(installCmd || UDEV_INSTALL_CMD, 'cmd')}
            >
              {copiedCmd ? 'Copied command' : 'Copy command'}
            </Button>
          </div>
          <pre className="overflow-x-auto rounded-lg border border-line bg-field px-3.5 py-2.5 font-mono text-[11.5px] text-body select-all whitespace-pre-wrap break-all">
            {installCmd}
          </pre>
        </div>

        {copyError && (
          <div role="status" aria-live="polite">
            <InfoBox tone="warn" icon="warning">
              {copyError}
            </InfoBox>
          </div>
        )}

        <div className="flex items-center justify-between border-t border-line-subtle pt-3">
          <span className="flex items-center gap-1.5 text-[12px] text-muted">
            <Icon name="info" size={14} />
            Unplug and replug USB-C once after reloading udev rules.
          </span>
          <Button variant="primary" size="sm" onClick={onClose}>
            Done
          </Button>
        </div>
      </div>
    </Modal>
  );
}
