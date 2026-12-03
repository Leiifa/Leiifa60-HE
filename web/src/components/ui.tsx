import type { ButtonHTMLAttributes, CSSProperties, ReactNode } from 'react';
import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { Icon, type IconName } from './Icon';

export type StatusTone = 'ok' | 'warn' | 'bad' | 'neutral' | 'accent';

const TONE_CLASSES: Record<StatusTone, { pill: string; dot: string }> = {
  ok: {
    pill: 'bg-ok-bg border-ok-border text-ok',
    dot: 'bg-ok',
  },
  warn: {
    pill: 'bg-warn-bg border-warn-border text-warn',
    dot: 'bg-warn',
  },
  bad: {
    pill: 'bg-bad-bg border-bad-border text-bad',
    dot: 'bg-bad',
  },
  neutral: {
    pill: 'bg-field border-line text-muted',
    dot: 'bg-muted',
  },
  accent: {
    pill: 'bg-panel-hi border-line text-accent',
    dot: 'bg-accent',
  },
};

export interface StatusPillProps {
  tone: StatusTone;
  children: ReactNode;
  dot?: boolean;
  onClick?: () => void;
  title?: string;
  className?: string;
}

export function StatusPill({
  tone,
  children,
  dot = true,
  onClick,
  title,
  className = '',
}: StatusPillProps) {
  const styles = TONE_CLASSES[tone];
  const base = `inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11.5px] font-semibold leading-5 whitespace-nowrap select-none ${styles.pill} ${
    onClick
      ? 'cursor-pointer transition-colors hover:brightness-115 active:scale-[0.99]'
      : ''
  } ${className}`;

  if (onClick) {
    return (
      <button type="button" onClick={onClick} title={title} className={base}>
        {dot && <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${styles.dot}`} />}
        <span>{children}</span>
      </button>
    );
  }

  return (
    <span title={title} className={base}>
      {dot && <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${styles.dot}`} />}
      <span>{children}</span>
    </span>
  );
}

export function Card({
  children,
  className = '',
  highlight = false,
}: {
  children: ReactNode;
  className?: string;
  highlight?: boolean;
}) {
  return (
    <div
      className={`rounded-xl border p-5 ${
        highlight
          ? 'bg-[#151A23] border-accent/45'
          : 'bg-[#12161E] border-[#1E2430]'
      } ${className}`}
    >
      {children}
    </div>
  );
}

export function CardTitle({
  children,
  icon,
  action,
  subtitle,
}: {
  children: ReactNode;
  icon?: IconName;
  action?: ReactNode;
  subtitle?: string;
}) {
  return (
    <div className="flex items-start justify-between gap-3">
      <div className="min-w-0">
        <div className="flex items-center gap-2">
          {icon && <Icon name={icon} size={16} className="text-accent" />}
          <h3 className="text-[14.5px] font-semibold tracking-[-0.01em] text-ink">
            {children}
          </h3>
        </div>
        {subtitle && (
          <p className="mt-0.5 text-[12.5px] leading-relaxed text-muted">{subtitle}</p>
        )}
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}

export function CapsLabel({
  children,
  className = '',
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`text-[10.5px] font-semibold uppercase tracking-[0.08em] text-muted ${className}`}
    >
      {children}
    </div>
  );
}

export function SpecRow({
  label,
  value,
  mono = false,
  last = false,
}: {
  label: string;
  value: ReactNode;
  mono?: boolean;
  last?: boolean;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-3 py-1.5 text-[12.5px] ${
        last ? '' : 'border-b border-line-subtle'
      }`}
    >
      <span className="text-muted shrink-0">{label}</span>
      <span
        className={`text-right text-ink truncate ${
          mono ? 'font-mono text-[12px]' : 'font-medium'
        }`}
      >
        {value}
      </span>
    </div>
  );
}

export function InfoBox({
  tone = 'neutral',
  icon = 'info',
  title,
  children,
  className = '',
}: {
  tone?: 'neutral' | 'warn' | 'bad' | 'ok';
  icon?: IconName;
  title?: string;
  children: ReactNode;
  className?: string;
}) {
  const map = {
    neutral: 'bg-field border-line-subtle text-body',
    warn: 'bg-warn-bg border-warn-border text-ink',
    bad: 'bg-bad-bg border-bad-border text-ink',
    ok: 'bg-ok-bg border-ok-border text-ink',
  } as const;
  const iconColor = {
    neutral: 'text-muted',
    warn: 'text-warn',
    bad: 'text-bad',
    ok: 'text-ok',
  } as const;

  return (
    <div
      className={`flex items-start gap-2.5 rounded-lg border px-3.5 py-2.5 text-[12.5px] leading-relaxed ${map[tone]} ${className}`}
    >
      <Icon name={icon} size={16} className={`mt-0.5 shrink-0 ${iconColor[tone]}`} />
      <div className="min-w-0 flex-1">
        {title && <div className="font-semibold text-ink mb-0.5">{title}</div>}
        <div className={tone === 'neutral' ? 'text-body' : 'text-ink/90'}>{children}</div>
      </div>
    </div>
  );
}

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'primary' | 'secondary' | 'danger' | 'ghost';
  size?: 'sm' | 'md';
  icon?: IconName;
}

export function Button({
  variant = 'secondary',
  size = 'md',
  icon,
  children,
  className = '',
  disabled,
  type = 'button',
  ...rest
}: ButtonProps) {
  const variants = {
    primary:
      'bg-accent text-on-accent border-transparent hover:bg-accent-hover font-semibold shadow-[0_1px_0_rgba(0,0,0,0.35)]',
    secondary:
      'bg-[#191E28] text-ink border-[#272E3D] hover:bg-[#212836] hover:border-[#343E52] font-medium',
    danger:
      'bg-bad-bg text-bad border-bad-border hover:bg-bad hover:text-white hover:border-bad font-semibold',
    ghost:
      'bg-transparent text-body border-transparent hover:bg-[#191E28] hover:text-ink font-medium',
  };
  const sizes = {
    sm: 'h-8 px-2.5 text-[12px] gap-1.5 rounded-md',
    md: 'h-9 px-3.5 text-[13px] gap-2 rounded-lg',
  };

  return (
    <button
      type={type}
      disabled={disabled}
      className={`inline-flex items-center justify-center border whitespace-nowrap transition-colors select-none ${
        variants[variant]
      } ${sizes[size]} ${
        disabled ? 'opacity-45 cursor-not-allowed pointer-events-none' : 'cursor-pointer'
      } ${className}`}
      {...rest}
    >
      {icon && <Icon name={icon} size={size === 'sm' ? 14 : 15} />}
      {children}
    </button>
  );
}

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
}

export function SegmentedControl<T extends string>({
  value,
  options,
  onChange,
  size = 'sm',
}: {
  value: T;
  options: readonly SegmentedOption<T>[];
  onChange: (next: T) => void;
  size?: 'xs' | 'sm';
}) {
  return (
    <div className="inline-flex items-center gap-0.5 rounded-lg border border-line-subtle bg-field p-0.5">
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            onClick={() => onChange(opt.value)}
            className={`rounded-md font-medium transition-colors cursor-pointer whitespace-nowrap ${
              size === 'xs' ? 'px-2 py-0.5 text-[11px]' : 'px-2.5 py-1 text-[12px]'
            } ${
              active
                ? 'bg-panel-hi text-ink border border-line shadow-xs'
                : 'text-muted hover:text-ink border border-transparent'
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'textarea:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
].join(', ');

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) => !el.hasAttribute('disabled') && el.getAttribute('aria-hidden') !== 'true',
  );
}

export function Modal({
  open,
  onClose,
  title,
  closable = true,
  maxWidthClass = 'max-w-[560px]',
  children,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  closable?: boolean;
  maxWidthClass?: string;
  children: ReactNode;
}) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const onCloseRef = useRef(onClose);
  const closableRef = useRef(closable);
  onCloseRef.current = onClose;
  closableRef.current = closable;

  useEffect(() => {
    if (!open) return;

    previousFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const dialog = dialogRef.current;
    if (dialog) {
      const focusables = getFocusableElements(dialog);
      (focusables[0] ?? dialog).focus();
    }

    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (closableRef.current) {
          e.preventDefault();
          e.stopPropagation();
          onCloseRef.current();
        }
        return;
      }

      if (e.key !== 'Tab' || !dialogRef.current) return;
      const focusables = getFocusableElements(dialogRef.current);
      if (focusables.length === 0) {
        e.preventDefault();
        dialogRef.current.focus();
        return;
      }
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = document.activeElement;
      const inside = active instanceof Node && dialogRef.current.contains(active);

      if (e.shiftKey) {
        if (!inside || active === first) {
          e.preventDefault();
          last.focus();
        }
      } else if (!inside || active === last) {
        e.preventDefault();
        first.focus();
      }
    };

    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      const prev = previousFocusRef.current;
      previousFocusRef.current = null;
      if (prev && prev.isConnected) {
        prev.focus();
      }
    };
  }, [open]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-[2px]"
      onMouseDown={(e) => {
        if (closable && e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
        className={`w-full ${maxWidthClass} max-h-[calc(100vh-2rem)] flex flex-col overflow-hidden rounded-xl border border-line bg-panel p-5 shadow-2xl focus:outline-none`}
      >
        <div className="mb-3 flex shrink-0 items-center justify-between gap-3">
          <h2 className="text-[16px] font-semibold text-ink">{title}</h2>
          {closable && (
            <button
              type="button"
              onClick={onClose}
              aria-label="Close modal"
              className="flex h-7 w-7 items-center justify-center rounded-md text-muted hover:bg-panel-hi hover:text-ink cursor-pointer"
            >
              <Icon name="close" size={14} />
            </button>
          )}
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
      </div>
    </div>
  );
}

export interface ToastItem {
  id: number;
  tone: 'ok' | 'warn' | 'bad';
  title: string;
  detail?: string;
}

export function ToastStack({
  toasts,
  onDismiss,
}: {
  toasts: readonly ToastItem[];
  onDismiss: (id: number) => void;
}) {
  if (toasts.length === 0) return null;
  const visible = toasts.slice(-3);
  return (
    <div
      role="region"
      aria-label="Notifications"
      aria-live="polite"
      className="fixed top-16 right-5 z-50 flex w-[330px] max-w-[calc(100vw-2.5rem)] flex-col gap-2 pointer-events-none"
    >
      {visible.map((t) => {
        const dotColor =
          t.tone === 'bad' ? 'bg-bad' : t.tone === 'warn' ? 'bg-warn' : 'bg-ok';
        return (
          <div
            key={t.id}
            role={t.tone === 'bad' ? 'alert' : 'status'}
            className="pointer-events-auto flex items-start gap-2.5 rounded-lg border border-line bg-panel-hi px-3 py-2.5 shadow-[0_10px_24px_rgba(0,0,0,0.45)]"
          >
            <span className={`mt-1.5 h-2 w-2 shrink-0 rounded-full ${dotColor}`} />
            <div className="min-w-0 flex-1">
              <div className="text-[12.5px] font-semibold text-ink break-words">
                {t.title}
              </div>
              {t.detail && (
                <div className="mt-0.5 text-[11.5px] leading-snug text-muted break-words line-clamp-3">
                  {t.detail}
                </div>
              )}
            </div>
            <button
              type="button"
              onClick={() => onDismiss(t.id)}
              aria-label="Dismiss notification"
              className="mt-0.5 text-muted hover:text-ink cursor-pointer p-1 shrink-0"
            >
              <Icon name="close" size={12} />
            </button>
          </div>
        );
      })}
    </div>
  );
}

export function HelpDot({ title }: { title: string }) {
  const [pinned, setPinned] = useState(false);
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const [popoverStyle, setPopoverStyle] = useState<CSSProperties | null>(null);
  const wrapRef = useRef<HTMLSpanElement | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const tooltipId = useId();
  const isOpen = pinned || hovered || focused;

  useEffect(() => {
    if (!isOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      if (wrapRef.current && e.target instanceof Node && !wrapRef.current.contains(e.target)) {
        setPinned(false);
        setHovered(false);
        setFocused(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        setPinned(false);
        setHovered(false);
        setFocused(false);
      }
    };
    window.addEventListener('mousedown', onMouseDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onMouseDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [isOpen]);

  useLayoutEffect(() => {
    if (!isOpen || !btnRef.current || typeof window === 'undefined') {
      setPopoverStyle(null);
      return;
    }
    const updatePos = () => {
      if (!btnRef.current) return;
      const rect = btnRef.current.getBoundingClientRect();
      const maxWidth = Math.min(280, window.innerWidth - 24);
      const half = maxWidth / 2;
      const centerX = rect.left + rect.width / 2;
      const left = Math.max(12, Math.min(window.innerWidth - maxWidth - 12, centerX - half));
      const placeBelow = rect.top < 110;
      setPopoverStyle({
        position: 'fixed',
        left: `${left}px`,
        width: `${maxWidth}px`,
        top: placeBelow ? `${rect.bottom + 8}px` : undefined,
        bottom: placeBelow ? undefined : `${window.innerHeight - rect.top + 8}px`,
        zIndex: 60,
      });
    };
    updatePos();
    window.addEventListener('scroll', updatePos, true);
    window.addEventListener('resize', updatePos);
    return () => {
      window.removeEventListener('scroll', updatePos, true);
      window.removeEventListener('resize', updatePos);
    };
  }, [isOpen]);

  return (
    <span
      ref={wrapRef}
      className="relative inline-flex items-center"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      <button
        ref={btnRef}
        type="button"
        aria-label="Show help"
        aria-expanded={isOpen}
        aria-describedby={tooltipId}
        onClick={() => {
          if (pinned) {
            setPinned(false);
            setHovered(false);
          } else {
            setPinned(true);
          }
        }}
        onFocus={() => setFocused(true)}
        onBlur={(e) => {
          if (wrapRef.current && e.relatedTarget instanceof Node && wrapRef.current.contains(e.relatedTarget)) {
            return;
          }
          setFocused(false);
          setPinned(false);
        }}
        className="inline-flex min-w-[20px] min-h-[20px] h-5 w-5 p-0.5 shrink-0 items-center justify-center rounded-full border border-[#2B3240] bg-[#161B24] text-[10.5px] font-semibold text-muted hover:text-ink hover:border-line focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 focus-visible:ring-offset-[#0D0F13] transition-colors select-none cursor-pointer"
      >
        ?
      </button>
      <span
        id={tooltipId}
        role="tooltip"
        style={isOpen ? (popoverStyle ?? undefined) : undefined}
        className={
          isOpen
            ? 'pointer-events-none rounded-lg border border-line bg-[#161B24] px-3 py-2 text-[12px] font-normal normal-case tracking-normal leading-relaxed text-body shadow-[0_12px_28px_rgba(0,0,0,0.65)]'
            : 'sr-only'
        }
      >
        {title}
      </span>
    </span>
  );
}

export interface SwitchProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
  tone?: 'accent' | 'teal';
  className?: string;
}

export function Switch({
  checked,
  onChange,
  label,
  disabled = false,
  tone = 'accent',
  className = '',
}: SwitchProps) {
  const trackClass = checked
    ? tone === 'teal'
      ? 'bg-[#14B8A6] border-[#2DD4BF]'
      : 'bg-accent border-accent'
    : 'bg-field border-line hover:border-[#343E52]';

  const thumbClass = checked
    ? `translate-x-[22px] ${tone === 'teal' ? 'bg-[#0D0F13]' : 'bg-on-accent'}`
    : 'translate-x-[3px] bg-muted';

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => {
        if (!disabled) onChange(!checked);
      }}
      className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-[#0D0F13] ${trackClass} ${
        disabled ? 'opacity-45 cursor-not-allowed pointer-events-none' : 'cursor-pointer'
      } ${className}`}
    >
      <span
        aria-hidden="true"
        className={`pointer-events-none inline-block h-4 w-4 rounded-full shadow-xs transition-transform duration-150 ease-out ${thumbClass}`}
      />
    </button>
  );
}

export interface SelectOption<T extends string = string> {
  readonly value: T;
  readonly label: string;
  readonly description?: string;
}

export interface SelectProps<T extends string = string> {
  value: T;
  onChange: (val: T) => void;
  options: readonly SelectOption<T>[];
  ariaLabel: string;
  disabled?: boolean;
  className?: string;
}

export function Select<T extends string = string>({
  value,
  onChange,
  options,
  ariaLabel,
  disabled = false,
  className = '',
}: SelectProps<T>) {
  const [open, setOpen] = useState(false);
  const selectedIndex = Math.max(
    0,
    options.findIndex((o) => o.value === value),
  );
  const [activeIndex, setActiveIndex] = useState(selectedIndex);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const listboxId = useId();

  useEffect(() => {
    setActiveIndex(selectedIndex);
  }, [selectedIndex]);

  useEffect(() => {
    if (!open) return;
    const onMouseDown = (e: MouseEvent) => {
      if (rootRef.current && e.target instanceof Node && !rootRef.current.contains(e.target)) {
        setOpen(false);
      }
    };
    window.addEventListener('mousedown', onMouseDown);
    return () => window.removeEventListener('mousedown', onMouseDown);
  }, [open]);

  useEffect(() => {
    if (!open || !listRef.current) return;
    const activeEl = listRef.current.children[activeIndex];
    if (activeEl instanceof HTMLElement && typeof activeEl.scrollIntoView === 'function') {
      activeEl.scrollIntoView({ block: 'nearest' });
    }
  }, [open, activeIndex]);

  const selectedOption = options.find((o) => o.value === value) ?? options[0];

  const commit = (idx: number) => {
    const opt = options[idx];
    if (!opt) return;
    onChange(opt.value);
    setOpen(false);
    triggerRef.current?.focus();
  };

  return (
    <div ref={rootRef} className={`relative inline-block ${className}`}>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={ariaLabel}
        aria-controls={open ? listboxId : undefined}
        onClick={() => {
          if (disabled) return;
          setActiveIndex(selectedIndex);
          setOpen((prev) => !prev);
        }}
        onKeyDown={(e) => {
          if (disabled || options.length === 0) return;
          if (!open) {
            if (
              e.key === 'ArrowDown' ||
              e.key === 'ArrowUp' ||
              e.key === 'Enter' ||
              e.key === ' '
            ) {
              e.preventDefault();
              setActiveIndex(selectedIndex);
              setOpen(true);
            }
            return;
          }

          if (e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            setOpen(false);
            triggerRef.current?.focus();
          } else if (e.key === 'Tab') {
            setOpen(false);
          } else if (e.key === 'ArrowDown') {
            e.preventDefault();
            setActiveIndex((i) => (i + 1) % options.length);
          } else if (e.key === 'ArrowUp') {
            e.preventDefault();
            setActiveIndex((i) => (i - 1 + options.length) % options.length);
          } else if (e.key === 'Home') {
            e.preventDefault();
            setActiveIndex(0);
          } else if (e.key === 'End') {
            e.preventDefault();
            setActiveIndex(options.length - 1);
          } else if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            commit(activeIndex);
          }
        }}
        className={`flex h-9 w-full items-center justify-between gap-2 rounded-lg border border-line bg-field px-3 text-left text-[12.5px] font-medium text-ink transition-colors hover:border-[#343E52] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-1 focus-visible:ring-offset-[#0D0F13] ${
          disabled ? 'opacity-45 cursor-not-allowed pointer-events-none' : 'cursor-pointer'
        }`}
      >
        <span className="truncate">{selectedOption?.label ?? ''}</span>
        <Icon
          name={open ? 'chev-up' : 'chev-down'}
          size={14}
          className="text-muted shrink-0"
        />
      </button>

      {open && (
        <div
          ref={listRef}
          id={listboxId}
          role="listbox"
          aria-label={ariaLabel}
          className="absolute left-0 top-full z-40 mt-1 min-w-full w-max max-w-[min(360px,calc(100vw-2rem))] max-h-64 overflow-y-auto rounded-lg border border-line bg-panel-hi p-1 shadow-[0_14px_32px_rgba(0,0,0,0.55)]"
        >
          {options.map((opt, idx) => {
            const isSelected = opt.value === value;
            const isActive = idx === activeIndex;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={isSelected}
                onMouseEnter={() => setActiveIndex(idx)}
                onClick={() => commit(idx)}
                className={`flex w-full items-center justify-between gap-2.5 rounded-md px-2.5 py-1.5 text-left transition-colors cursor-pointer ${
                  isActive
                    ? 'bg-panel-hover text-ink'
                    : isSelected
                    ? 'text-ink'
                    : 'text-body hover:bg-panel-hover hover:text-ink'
                }`}
              >
                <div className="min-w-0 flex-1">
                  <div className="text-[12.5px] font-medium leading-snug truncate">
                    {opt.label}
                  </div>
                  {opt.description && (
                    <div className="text-[11px] leading-snug text-muted break-words">
                      {opt.description}
                    </div>
                  )}
                </div>
                {isSelected && (
                  <Icon name="check" size={13} className="text-accent shrink-0" />
                )}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

export function MiniKeyboard({ finish }: { finish: 'white' | 'black' }) {
  const caseBg = finish === 'white' ? '#E9E9EC' : '#2A2B2F';
  const keyBg = finish === 'white' ? '#C4C5CB' : '#45464C';
  return (
    <div
      className="flex shrink-0 flex-col gap-[1px] rounded-[3px] p-[3px]"
      style={{ backgroundColor: caseBg }}
      aria-hidden="true"
    >
      {[0, 1, 2, 3].map((r) => (
        <div key={r} className="flex gap-[1px]">
          {[0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((c) => (
            <span
              key={c}
              className="block h-[3px] w-[4px] rounded-[0.5px]"
              style={{ backgroundColor: keyBg }}
            />
          ))}
        </div>
      ))}
    </div>
  );
}
