import type { CSSProperties } from 'react';

/**
 * All 70 SVG icon glyphs bundled in `/public/icons/` (originating from `assets/icons/`).
 * Includes the 33 core UI/lighting icons plus Advanced Key badges, Remap presets, and keycap glyphs.
 */
export const ICON_NAMES = [
  'actuation',
  'advanced',
  'ak-dks',
  'ak-mt',
  'ak-rs',
  'ak-socd',
  'ak-tgl',
  'arrow-back',
  'backup',
  'cat-basic',
  'cat-extended',
  'check',
  'chev-down',
  'chev-up',
  'close',
  'doc',
  'eyedropper',
  'fx-breath',
  'fx-custom',
  'fx-cycle',
  'fx-off',
  'fx-reactive',
  'fx-static',
  'fx-wave',
  'general',
  'help',
  'info',
  'key-arrow-down',
  'key-arrow-left',
  'key-arrow-right',
  'key-arrow-up',
  'key-bright-down',
  'key-bright-up',
  'key-media-next',
  'key-media-play',
  'key-media-prev',
  'key-media-stop',
  'key-mouse-4',
  'key-mouse-5',
  'key-mouse-l',
  'key-mouse-m',
  'key-mouse-r',
  'key-vol-down',
  'key-vol-mute',
  'key-vol-up',
  'keyboard',
  'leiifa-mark',
  'lighting',
  'media',
  'minus',
  'mouse',
  'preset-1337',
  'preset-abc',
  'preset-colemak',
  'preset-default',
  'preset-dvorak',
  'preset-function',
  'preset-workman',
  'quick',
  'rapid',
  'redo',
  'remap',
  'search',
  'settings',
  'sidebar-collapse',
  'sidebar-expand',
  'switch',
  'trash',
  'undo',
  'warning',
] as const;

export type IconName = (typeof ICON_NAMES)[number];

export function iconSrc(name: IconName): string {
  return `/icons/${name}.svg`;
}

export interface IconProps {
  name: IconName;
  /** Icon width & height in pixels (or CSS length string). Defaults to `18`. */
  size?: number | string;
  /** Optional explicit CSS colour; defaults to `currentColor` so Tailwind `text-*` classes tint crisply. */
  color?: string;
  className?: string;
  style?: CSSProperties;
  title?: string;
  'aria-label'?: string;
}

/**
 * Crisp monochrome SVG icon tinted via CSS mask so any Tailwind `text-*` or CSS variable
 * (`var(--accent)`, `currentColor`) renders with razor-sharp vector edges.
 */
export function Icon({
  name,
  size = 18,
  color,
  className = '',
  style,
  title,
  'aria-label': ariaLabel,
}: IconProps) {
  const url = `url("${iconSrc(name)}")`;
  const dim = typeof size === 'number' ? `${size}px` : size;

  const maskStyle: CSSProperties = {
    display: 'inline-block',
    width: dim,
    height: dim,
    minWidth: dim,
    minHeight: dim,
    flexShrink: 0,
    backgroundColor: color ?? 'currentColor',
    WebkitMaskImage: url,
    maskImage: url,
    WebkitMaskRepeat: 'no-repeat',
    maskRepeat: 'no-repeat',
    WebkitMaskPosition: 'center',
    maskPosition: 'center',
    WebkitMaskSize: 'contain',
    maskSize: 'contain',
    verticalAlign: 'middle',
    ...style,
  };

  return (
    <span
      role={ariaLabel ? 'img' : undefined}
      aria-label={ariaLabel}
      aria-hidden={ariaLabel ? undefined : true}
      title={title}
      className={className}
      style={maskStyle}
    />
  );
}

export default Icon;
