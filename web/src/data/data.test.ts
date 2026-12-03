import { describe, expect, it } from 'vitest';
import {
  HELP_FAQ,
  HELP_GLOSSARY,
  HELP_LINUX_UDEV_RULE,
  HELP_POPOVERS,
  HELP_SECTIONS,
  searchHelpContent,
} from './helpContent';
import {
  GAMEPAD_BUTTON_OPTIONS,
  KC_SP_BOOT,
  KC_TRANSPARENT,
  KEYCODES,
  KEYCODE_CATEGORIES,
  REMAP_PRESETS,
  buildRemapPreset,
  domCodeToLibhmkKeycode,
  formatGamepadButton,
  formatKeycode,
  isBlockedLibhmkKeycode,
  searchKeycodes,
} from './keycodes';

describe('keycodes catalog (libhmk)', () => {
  it('excludes SP_BOOT (0xD4) from KEYCODES and flags it blocked', () => {
    expect(isBlockedLibhmkKeycode(KC_SP_BOOT)).toBe(true);
    expect(KEYCODES.some((k) => k.code === KC_SP_BOOT)).toBe(false);
    expect(formatKeycode(KC_SP_BOOT)).toBe('Boot (Blocked)');
  });

  it('formats and searches keycodes cleanly across categories', () => {
    expect(KEYCODE_CATEGORIES).toContain('Basic');
    expect(KEYCODE_CATEGORIES).toContain('Modifiers');
    expect(formatKeycode(KC_TRANSPARENT, { compact: true })).toBe('▽');
    expect(formatKeycode(KC_TRANSPARENT)).toBe('Trans');
    expect(formatKeycode(0x02)).toBe('A');
    expect(formatKeycode(0x7c)).toBe('L-Shift');
    expect(formatKeycode(0x2a, { wide: true })).toBe('Spacebar');

    const arrows = searchKeycodes('arrow', 'Navigation');
    expect(arrows.map((a) => a.shortLabel)).toEqual(['Up', 'Down', 'Left', 'Right']);

    const macroKeys = searchKeycodes('fn', 'All', { macroOnly: true });
    expect(macroKeys.some((k) => k.code === 0xc1)).toBe(false);
  });

  it('builds all 7 desktop remap presets with exact 61-key length and no SP_BOOT', () => {
    expect(REMAP_PRESETS).toHaveLength(7);
    for (const preset of REMAP_PRESETS) {
      const km = buildRemapPreset(preset.id);
      expect(km).toHaveLength(61);
      expect(km.includes(KC_SP_BOOT)).toBe(false);
    }
    expect(domCodeToLibhmkKeycode('KeyW')).toBe(0x18);
    expect(domCodeToLibhmkKeycode('Space')).toBe(0x2a);
    expect(GAMEPAD_BUTTON_OPTIONS).toHaveLength(26);
    expect(formatGamepadButton(24, true)).toBe('LT');
  });
});

describe('helpContent catalog', () => {
  it('provides plain-English sections, popovers, FAQ, glossary, and Linux udev rule', () => {
    expect(HELP_SECTIONS.length).toBeGreaterThanOrEqual(7);
    expect(HELP_FAQ.length).toBeGreaterThanOrEqual(5);
    expect(HELP_GLOSSARY.length).toBeGreaterThanOrEqual(8);
    expect(HELP_POPOVERS.tachyonMode.title).toContain('Tachyon');
    expect(HELP_LINUX_UDEV_RULE).toContain('373b');

    const res = searchHelpContent('boot0');
    expect(res.sections.some((s) => s.id === 'firmware-recovery')).toBe(true);
    const udevRes = searchHelpContent('udev');
    expect(udevRes.sections.some((s) => s.id === 'webhid-linux-udev')).toBe(true);
  });
});
