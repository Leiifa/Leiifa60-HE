import { useMemo, useState } from 'react';
import {
  KEYCODE_CATEGORIES,
  searchKeycodes,
  type KeycodeCategory,
} from '@/data/keycodes';
import { Icon } from '@/components/Icon';

export interface KeycodePickerInlineProps {
  selectedCode: number;
  onSelect: (code: number) => void;
  onClose?: () => void;
  title?: string;
  /** When true, only includes standard HID keys valid inside macros / simple taps. */
  macroOnly?: boolean;
}

const QUICK_CATEGORIES: readonly (KeycodeCategory | 'All')[] = [
  'All',
  ...KEYCODE_CATEGORIES.filter((c) => c !== 'Macro'),
];

export function KeycodePickerInline({
  selectedCode,
  onSelect,
  onClose,
  title = 'Choose keycode',
  macroOnly = false,
}: KeycodePickerInlineProps) {
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState<KeycodeCategory | 'All'>('All');

  const results = useMemo(
    () => searchKeycodes(query, category, { macroOnly }),
    [query, category, macroOnly],
  );

  return (
    <div className="flex flex-col gap-2.5 rounded-lg border border-accent/60 bg-chrome p-3 shadow-lg">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[12px] font-semibold text-accent">{title}</span>
        {onClose && (
          <button
            type="button"
            onClick={onClose}
            aria-label="Close keycode picker"
            className="flex h-6 w-6 items-center justify-center rounded text-muted hover:bg-panel-hi hover:text-ink cursor-pointer"
          >
            <Icon name="close" size={12} />
          </button>
        )}
      </div>

      {/* Search */}
      <div className="relative flex items-center">
        <Icon name="search" size={13} className="pointer-events-none absolute left-2.5 text-muted" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search key (e.g. Shift, Esc, Space, Fn L1, F5)…"
          autoFocus
          className="h-8 w-full rounded-md border border-line bg-field pl-8 pr-7 text-[12px] text-ink placeholder:text-muted focus:border-accent focus:outline-none"
        />
        {query && (
          <button
            type="button"
            onClick={() => setQuery('')}
            className="absolute right-2 text-muted hover:text-ink cursor-pointer"
          >
            <Icon name="close" size={11} />
          </button>
        )}
      </div>

      {/* Category Pills */}
      <div className="flex flex-wrap gap-1">
        {QUICK_CATEGORIES.map((cat) => {
          const on = category === cat;
          return (
            <button
              key={cat}
              type="button"
              onClick={() => setCategory(cat)}
              className={`rounded px-2 py-0.5 text-[10.5px] font-medium transition-colors cursor-pointer ${
                on
                  ? 'bg-accent text-on-accent font-semibold'
                  : 'bg-field text-muted hover:bg-panel-hi hover:text-ink'
              }`}
            >
              {cat}
            </button>
          );
        })}
      </div>

      {/* Keycode Grid */}
      <div className="grid max-h-44 grid-cols-4 gap-1 overflow-y-auto pr-1 sm:grid-cols-6">
        {results.map((item) => {
          const active = item.code === selectedCode;
          return (
            <button
              key={item.code}
              type="button"
              title={`${item.label} (0x${item.code.toString(16).toUpperCase().padStart(2, '0')})`}
              onClick={() => onSelect(item.code)}
              className={`flex h-7 items-center justify-center gap-1 rounded border px-1.5 text-[11px] font-medium transition-colors truncate cursor-pointer ${
                active
                  ? 'border-accent bg-accent text-on-accent font-bold'
                  : 'border-line-subtle bg-field text-ink hover:border-accent hover:bg-panel-hi'
              }`}
            >
              {item.icon && <Icon name={item.icon} size={12} />}
              <span className="truncate">{item.shortLabel}</span>
            </button>
          );
        })}
        {results.length === 0 && (
          <div className="col-span-full py-4 text-center text-[12px] text-muted">
            No matching keycodes.
          </div>
        )}
      </div>
    </div>
  );
}
