import type { IconName } from '../components/Icon';

/**
 * Plain-English Help sections, inline "?" popovers, FAQ, WebHID/Linux udev/BOOT0 recovery
 * guides, and feature glossary for Leiifa60 HE Web.
 *
 * Mirrors `d:\Madlions\src\bin\leiifa60-he\help.rs` and extends it with browser WebHID,
 * Linux udev permissions, and DuckBread IAP / BOOT0 recovery documentation.
 */

export const HELP_LINUX_UDEV_RULE =
  'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="373b", MODE="0666", TAG+="uaccess"';

export const HELP_LINUX_UDEV_INSTALL_CMD =
  `echo '${HELP_LINUX_UDEV_RULE}' | sudo tee /etc/udev/rules.d/99-mad60he.rules && sudo udevadm control --reload-rules && sudo udevadm trigger`;

export const HELP_OFFICIAL_STOCK_URL =
  'https://cdn.atk.pro/device/download/keyboard/mad60/MAD60HEV2_%E6%97%97%E8%88%B0%E7%89%88_V101.bin';

export type HelpTopicId =
  | 'actuation'
  | 'rapidTrigger'
  | 'rtSensitivity'
  | 'rtSplit'
  | 'deadzone'
  | 'continuousRt'
  | 'visualFeedback'
  | 'switchSelector'
  | 'calibration'
  | 'layeredRgb'
  | 'lightingIndicators'
  | 'tachyonMode'
  | 'brightnessCap'
  | 'customProfiles'
  | 'customLayers'
  | 'remap'
  | 'macros'
  | 'advanced'
  | 'gamepadAnalog'
  | 'pollingRate'
  | 'backups'
  | 'firmwareUpdater';

export interface HelpPopover {
  readonly id: HelpTopicId;
  readonly title: string;
  readonly paragraphs: readonly string[];
}

export const HELP_POPOVERS: Readonly<Record<HelpTopicId, HelpPopover>> = {
  actuation: {
    id: 'actuation',
    title: 'Actuation Point',
    paragraphs: [
      'Sets how far a key must travel before it registers.',
      'Use 0.3–1.0 mm for fast competitive response, or 1.2–2.0 mm for comfortable everyday typing.',
    ],
  },
  rapidTrigger: {
    id: 'rapidTrigger',
    title: 'Rapid Trigger',
    paragraphs: [
      'Dynamically resets a key the instant it lifts and re-actuates the instant it presses back down.',
      'Ideal for movement keys like WASD; keep it off on keys you rest on or hold steadily.',
    ],
  },
  rtSensitivity: {
    id: 'rtSensitivity',
    title: 'Rapid Trigger Sensitivity',
    paragraphs: [
      'Distance a key must move up to release and down to press again once past its actuation point.',
      'Start around 0.2–0.4 mm, then lower it for a sharper response as needed.',
    ],
  },
  rtSplit: {
    id: 'rtSplit',
    title: 'Split Press & Release',
    paragraphs: [
      'Set independent travel distances for downward actuation and upward release.',
      'A slightly larger release distance helps prevent accidental resets while holding a key.',
    ],
  },
  deadzone: {
    id: 'deadzone',
    title: 'Deadzones',
    paragraphs: [
      'Buffers ignored at the top and bottom of key travel to filter out light resting touches and bottom-out wobble.',
      'Raise the top deadzone to prevent stray presses, or the bottom deadzone to stop Rapid Trigger chatter at full press.',
    ],
  },
  continuousRt: {
    id: 'continuousRt',
    title: 'Continuous Rapid Trigger',
    paragraphs: [
      'Keeps Rapid Trigger active all the way until a key fully returns to rest, rather than stopping above actuation.',
      'Enable for the fastest counter-strafing and repeat inputs.',
    ],
  },
  visualFeedback: {
    id: 'visualFeedback',
    title: 'Live Key Travel',
    paragraphs: [
      'Displays real-time press depth for selected keys straight from the magnetic sensors.',
      'Keys highlight as they cross the actuation line so you can dial in thresholds by feel.',
    ],
  },
  switchSelector: {
    id: 'switchSelector',
    title: 'Switch Model & Travel',
    paragraphs: [
      'Match each key to the physical travel of the magnetic switch installed (3.4 mm, 3.5 mm, or 4.0 mm).',
      'Accurate travel labels ensure every actuation and Rapid Trigger distance reads true in millimeters.',
    ],
  },
  calibration: {
    id: 'calibration',
    title: 'Switch Calibration',
    paragraphs: [
      'Measures exact rest and bottom-out points for every magnetic switch so millimeter readings stay precise.',
      'Press each highlighted key firmly to the bottom 2–3 times until it turns green, then save.',
    ],
  },
  layeredRgb: {
    id: 'layeredRgb',
    title: 'Lighting Studio',
    paragraphs: [
      'Combine a Base Layer (Off, Solid, Gradient, or Per-Key Paint) with up to 4 stackable Effect Layers, including Live RT Depth Glow.',
      'Start from a preset or fine-tune each layer’s speed, direction, blend mode, opacity, and colors.',
    ],
  },
  lightingIndicators: {
    id: 'lightingIndicators',
    title: 'Caps Lock & Fn Indicators (LeiifaMLv2)',
    paragraphs: [
      'Lights Caps Lock whenever host Caps Lock is active, and highlights mapped keys while holding Fn 1, Fn 2, or Fn 3.',
      'Choose a single layer color or automatic Smart Groups (Nav, F-Keys, Media, Profiles/Sys) with optional Active Profile highlight and Tachyon-safe event updates.',
    ],
  },
  tachyonMode: {
    id: 'tachyonMode',
    title: 'Real Tachyon Mode',
    paragraphs: [
      'Freezes RGB animations and stops periodic SPI LED frame traffic for minimum scan-loop jitter during competitive play.',
      'Static key lighting stays lit, and with "Show in Tachyon" enabled, LeiifaMLv2 Caps/Fn indicators still update cleanly on key events.',
    ],
  },
  brightnessCap: {
    id: 'brightnessCap',
    title: '70% / 100% LED Rail Brightness Cap',
    paragraphs: [
      'Caps global brightness at 70% by default to keep USB 5V rail voltage rock-solid on hubs and longer cables.',
      'Unlock 100% on a direct, high-power USB-C port; switch back to 70% if you ever notice flicker or disconnect.',
    ],
  },
  customProfiles: {
    id: 'customProfiles',
    title: 'Onboard Profiles (P1–P4)',
    paragraphs: [
      'Store 4 independent setups in onboard flash, each with its own actuation, Rapid Trigger, keymap, advanced keys, macros, and gamepad layout.',
      'Switch profiles instantly, duplicate a favorite as a starting point, or reset one to defaults.',
    ],
  },
  customLayers: {
    id: 'customLayers',
    title: 'Layers (Main & Fn 1–3)',
    paragraphs: [
      'Use Main Layer for everyday typing and add up to 3 Fn layers for arrows, F-keys, media controls, and profile switches.',
      'Transparent keys (▽) on any Fn layer automatically fall through to the Main Layer underneath.',
    ],
  },
  remap: {
    id: 'remap',
    title: 'Key Remapping',
    paragraphs: [
      'Reassign any key across 4 layers by clicking or dragging keycodes from the palette onto the keyboard, or applying a layout preset.',
      'All edits stay in your draft until you review and click Apply Changes.',
    ],
  },
  macros: {
    id: 'macros',
    title: '128-Node Macros',
    paragraphs: [
      'Record timed sequences of key presses, releases, and delays into the 128-node onboard macro pool, then bind them to any key.',
      'Use live recording or build steps manually, then review and apply to save onboard.',
    ],
  },
  advanced: {
    id: 'advanced',
    title: '32-Slot Advanced Keys',
    paragraphs: [
      'Configure Rappy Snappy (depth-priority), SOCD / Null Bind, Dynamic Keystroke (DKS), Mod-Tap (MT), and Toggle Key (TGL).',
      'Bind multiple actions to press depth, tap vs. hold, or opposing key pairs across up to 32 slots per profile.',
    ],
  },
  gamepadAnalog: {
    id: 'gamepadAnalog',
    title: 'Analog Gamepad',
    paragraphs: [
      'Maps magnetic key travel to smooth Xbox controller sticks and analog triggers for gradual steering, walking, and throttle control.',
      'Shape the response with the interactive 4-point curve editor and verify live movement in the virtual controller tester.',
    ],
  },
  pollingRate: {
    id: 'pollingRate',
    title: 'USB Polling Rate',
    paragraphs: [
      'Choose 8000 Hz (0.125 ms) for minimum latency, or 1000 Hz (1 ms) for legacy BIOS screens and KVM compatibility.',
      'Reboot the keyboard after changing this setting for the new USB polling rate to take effect.',
    ],
  },
  backups: {
    id: 'backups',
    title: '4-Profile Backups & Restore',
    paragraphs: [
      'Export all 4 onboard profiles, global options, lighting, macros, and local preferences (nicknames, switch travel) to one portable JSON file.',
      'Importing a backup loads it into your draft so you can inspect every change before writing to the keyboard.',
    ],
  },
  firmwareUpdater: {
    id: 'firmwareUpdater',
    title: 'Verified Firmware Updater',
    paragraphs: [
      'Upgrade from Stock (HE 1.01) to LeiifaMLv2 v2.11, update LeiifaMLv2 builds, or revert to your verified official Stock HE 1.01 image directly in the browser.',
      'Every image is cryptographically verified offline before flashing, and the 32 KB factory DuckBread bootloader at 0x08000000 is never touched.',
    ],
  },
};

export type HelpSectionCategory =
  | 'Performance'
  | 'Lighting'
  | 'Remap & Macros'
  | 'Advanced Keys'
  | 'Browser & USB'
  | 'Firmware & Recovery';

export interface HelpGuideSection {
  readonly id: string;
  readonly title: string;
  readonly category: HelpSectionCategory;
  readonly icon: IconName;
  readonly summary: string;
  readonly bullets: readonly string[];
  readonly codeBlock?: {
    readonly label: string;
    readonly code: string;
  };
  readonly tags: readonly string[];
}

export const HELP_SECTIONS: readonly HelpGuideSection[] = [
  {
    id: 'performance-rt',
    title: 'Performance, Actuation & Rapid Trigger',
    category: 'Performance',
    icon: 'rapid',
    summary: 'Dial in actuation depth, instant reset sensitivity, Continuous RT, and 4 onboard profiles.',
    bullets: [
      'Actuation Point sets how far a key must travel to register: 1.2–2.0 mm feels natural for typing; 0.3–1.0 mm gives hair-trigger game response.',
      'Rapid Trigger releases a key the instant your finger lifts and re-actuates the instant it dips, ideal for counter-strafing on WASD.',
      'Continuous Rapid Trigger keeps Rapid Trigger active all the way until the key returns fully to rest instead of resetting above actuation.',
      'Every edit stays safely in your Draft until you review the diff and click Apply Changes (Ctrl+Z / Ctrl+Y undo & redo work everywhere).',
    ],
    tags: ['actuation', 'rapid trigger', 'continuous rt', 'deadzone', 'profiles', 'wasd', 'draft'],
  },
  {
    id: 'switches-calibration',
    title: 'Switch Travel & Guided Calibration',
    category: 'Performance',
    icon: 'switch',
    summary: 'Match mixed magnetic switches (3.4 / 3.5 / 4.0 mm) and calibrate rest/bottom-out span.',
    bullets: [
      'Set each key’s physical switch travel (3.4 mm, 3.5 mm, or 4.0 mm) so millimeter sliders match the real switch stem underneath. Travel labels are stored locally in your browser and included in JSON backups.',
      'Run Guided Key Calibration whenever you swap switches or see flagged keys. Press each highlighted key firmly to the bottom 2–3 times until it turns green, then save.',
      'Browser note: During full-board web calibration, Leiifa60 HE Web suppresses normal page keystrokes, but OS-level shortcuts like the Windows key or Alt+Tab are still intercepted by your operating system. Press those gently or calibrate them individually.',
    ],
    tags: ['switch', 'travel', '3.4', '3.5', '4.0', 'calibration', '0xe8', '0xe9', 'swapped'],
  },
  {
    id: 'lighting-tachyon',
    title: 'Lighting Studio, Smart Indicators & Tachyon Mode',
    category: 'Lighting',
    icon: 'lighting',
    summary: 'Stack Base + 4 FX layers, configure Caps Lock & Fn Smart Group indicators, or enable Real Tachyon.',
    bullets: [
      'Combine a Base Layer (Off, Solid, Gradient, or Per-Key Paint) with up to 4 stackable Effect Layers, including Live RT Depth Glow, Rainbow Wave, Breathing, Reactive Fade, and Shockwave Ripple.',
      'LeiifaMLv2 Smart Indicators light Caps Lock when active and highlight mapped keys while holding Fn 1–3, either in one layer color or automatic Smart Groups (Nav, F-Keys, Media, Profiles/Sys) with Active Profile highlight.',
      'Real Tachyon Mode freezes animated effects to eliminate continuous SPI LED frame traffic for lowest scan jitter. With "Show in Tachyon" enabled, LeiifaMLv2 indicators still update cleanly on key events.',
      'Global brightness is capped at 70% by default for rock-solid USB power; unlock 100% only on a direct, high-power USB-C port.',
    ],
    tags: ['rgb', 'lighting', 'indicators', 'caps lock', 'fn', 'tachyon', 'brightness', '70%', '100%'],
  },
  {
    id: 'remap-macros-gamepad',
    title: '4-Layer Remap, 128-Node Macros & Analog Gamepad',
    category: 'Remap & Macros',
    icon: 'remap',
    summary: 'Customize 4 keymap layers, build timed macros within 128 nodes, or map smooth Xbox analog sticks.',
    bullets: [
      'Use Layer 0 (Main) for everyday typing and Layers 1–3 (Fn1–Fn3) for arrows, F-keys, media, and profile switches. Transparent keys (▽) fall through to the base layer.',
      'Apply one-click layout presets (Default, Function, Dvorak, Colemak, Workman, 1337, ABC) or drag and drop keycodes from the searchable palette.',
      'Record timed macros directly from your keyboard or edit Press/Release/Tap/Delay steps manually within the 128-node onboard budget.',
      'Analog Gamepad turns magnetic travel into smooth Xbox left/right sticks and LT/RT triggers. Shape the sensitivity with the interactive 4-point curve editor.',
    ],
    tags: ['remap', 'layers', 'fn', 'macros', '128', 'gamepad', 'xbox', 'xinput', 'curve', 'analog'],
  },
  {
    id: 'advanced-keys-guide',
    title: '32-Slot Advanced Keys',
    category: 'Advanced Keys',
    icon: 'advanced',
    summary: 'Pro movement resolution (Rappy Snappy & SOCD) plus multi-action keys (DKS, Mod-Tap, Toggle).',
    bullets: [
      'Rappy Snappy (RS) compares two opposing keys in real time and always prioritizes whichever key is pressed deeper.',
      'Snappy Tappy (SOCD / Null Bind) cleanly resolves opposing inputs (like A + D) using Last Input Wins, Key 1 Priority, Key 2 Priority, or Neutral.',
      'Dynamic Keystroke (DKS) triggers up to 4 independent bindings across shallow press, bottom-out, shallow release, and full release.',
      'Mod-Tap (MT) sends one key on quick tap and a modifier on hold; Toggle Key (TGL) latches a key down until tapped again.',
    ],
    tags: ['advanced', 'rs', 'rappy snappy', 'socd', 'null bind', 'dks', 'mt', 'mod tap', 'toggle', 'tgl'],
  },
  {
    id: 'webhid-linux-udev',
    title: 'WebHID Browser Requirements & Linux Permissions',
    category: 'Browser & USB',
    icon: 'keyboard',
    summary: 'Zero-install USB communication via Chromium WebHID, plus one-line Linux udev setup.',
    bullets: [
      'WebHID requires a Chromium-based desktop browser (Google Chrome 89+, Microsoft Edge 89+, Opera, or Brave) served over HTTPS (or localhost). Firefox and Safari do not support WebHID.',
      'Each USB mode (Stock 373B:1122, LeiifaMLv2 373B:1123, Bootloader 373B:210D) has its own USB Product ID, so the browser asks you to click your keyboard once when switching modes during firmware flashing.',
      'Close the desktop Leiifa60 HE app or any other keyboard configurator before connecting in the browser so the Raw HID interface is not exclusively locked.',
      'On Linux, add the udev rule below and replug your keyboard so Chromium can open hidraw devices for Vendor ID 373B without root:',
    ],
    codeBlock: {
      label: 'Linux udev rule (VID 373B · Stock, LeiifaMLv2 & Bootloader)',
      code: HELP_LINUX_UDEV_INSTALL_CMD,
    },
    tags: ['webhid', 'chrome', 'edge', 'firefox', 'safari', 'linux', 'udev', '373b', 'permissions', 'hidraw'],
  },
  {
    id: 'firmware-recovery',
    title: 'Firmware Safety, Stock Backup & BOOT0 Recovery',
    category: 'Firmware & Recovery',
    icon: 'warning',
    summary: 'How verified DuckBread IAP flashing protects your keyboard, plus last-resort BOOT0 recovery.',
    bullets: [
      'Every firmware image is verified locally before a single byte is erased: VID:PID header, payload checksum, 0x08010000 load base, Cortex-M4 vector table, non-looping Page-0 fault handlers, and Page-0 MD60 self-CRC32 for LeiifaMLv2 builds.',
      'The factory 32 KB DuckBread IAP bootloader (0x08000000–0x08007FFF) is never erased or overwritten. If a cable is bumped mid-flash, the board stays in Bootloader Mode (373B:210D) so you can simply reconnect and flash again.',
      'Before upgrading from Stock HE 1.01, download your stock-default.json configuration backup and optionally save the official Stock HE 1.01 .bin from ATK’s CDN so you can revert anytime.',
      'Last-resort hardware recovery (AT32 ROM USB DFU 2E3C:DF11): if your board ever fails to enumerate as 373B:1122/1123/210D, unplug USB-C, hold the physical BOOT0 pad/switch on the PCB while reconnecting USB-C, and restore using Artery ISP/DFU tools or the native desktop madctl CLI.',
    ],
    tags: ['firmware', 'flash', 'iap', '210d', 'boot0', 'dfu', '2e3c', 'df11', 'recovery', 'brick', 'stock', 'v2.11', 'leiifamlv2'],
  },
  {
    id: 'native-desktop-app',
    title: 'Native Desktop Studio (leiifa60-he.exe)',
    category: 'Browser & USB',
    icon: 'doc',
    summary: 'Need offline flashing, full Stock HE 1.01 tuning, or non-Chromium access? Use the native app.',
    bullets: [
      'Leiifa60 HE Web provides the complete LeiifaMLv2 v2.11 studio plus Lean Stock upgrade, backup/restore, and verified IAP flashing straight in your browser.',
      'The native Rust desktop app (leiifa60-he.exe) and CLI (madctl) share the exact same protocol, backup JSON format, and Obsidian-Slate design, and also support full offline operation and Windows Sleep/Power APIs.',
      'JSON backups exported from Leiifa60 HE Web (4-profile LeiifaMLv2 backups and Stock stock-default.json backups) are 100% compatible with the desktop app.',
    ],
    tags: ['desktop', 'native', 'exe', 'madctl', 'offline', 'rust', 'backup', 'compatible'],
  },
];

export interface HelpFaqItem {
  readonly id: string;
  readonly question: string;
  readonly answer: string;
  readonly category: HelpSectionCategory;
  readonly tags: readonly string[];
}

export const HELP_FAQ: readonly HelpFaqItem[] = [
  {
    id: 'faq-v1-blocked',
    question: 'Does this work with MAD60 HE V1 (non-V2) keyboards?',
    answer:
      'No. Leiifa60 HE Web strictly supports the MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7, PIDs 1122/1123/210D). MAD60 HE V1 PIDs (0x1053–0x105D) are explicitly blocked in both device detection and the firmware verifier to prevent hardware damage.',
    category: 'Firmware & Recovery',
    tags: ['v1', 'v2', 'compatibility', 'blocked', 'pid'],
  },
  {
    id: 'faq-browser-picker-twice',
    question: 'Why does Chrome ask me to select the keyboard again during a firmware flash?',
    answer:
      'WebHID scopes permissions per USB Product ID. When your keyboard reboots from Stock (373B:1122) or LeiifaMLv2 (373B:1123) into DuckBread IAP Bootloader (373B:210D), it enumerates as a different USB PID, so the browser requires a single click to authorize the bootloader interface.',
    category: 'Browser & USB',
    tags: ['webhid', 'picker', 'bootloader', '210d', 'permission'],
  },
  {
    id: 'faq-stock-bin-not-bundled',
    question: 'Why do I need to download the official Stock HE 1.01 .bin separately?',
    answer:
      'Leiifa60 HE Web does not redistribute proprietary factory binaries. Instead, we link directly to MADLIONS/ATK’s official CDN and verify your local file’s exact header, checksum, vector table, and SHA-256 (6e7a8ddb…) completely offline in your browser before flashing.',
    category: 'Firmware & Recovery',
    tags: ['stock', 'bin', 'cdn', 'sha256', 'revert'],
  },
  {
    id: 'faq-chip-vs-local',
    question: 'Which settings are stored on the keyboard vs. in my browser?',
    answer:
      'All 4 profiles (actuation, Rapid Trigger, 4-layer keymaps, 32 Advanced Keys, 128-node macros, Analog Gamepad, RGB layers, LeiifaMLv2 indicators, switch types, Tachyon, 1/8 kHz polling) live directly in the keyboard’s onboard flash. Profile nicknames/icons, accent color, and White/Black finish are stored in browser localStorage and exported inside your JSON backups.',
    category: 'Performance',
    tags: ['storage', 'localstorage', 'flash', 'eeprom', 'nicknames', 'backup'],
  },
  {
    id: 'faq-unplugged-mid-flash',
    question: 'What happens if USB disconnects or my tab closes while flashing?',
    answer:
      'The 32 KB factory bootloader at 0x08000000 is never erased, and LeiifaMLv2 v2.11 includes a Page-0 MD60 self-CRC32 check. If flashing is interrupted, the keyboard stays safely in Bootloader Mode (373B:210D); just reconnect in the Firmware tab and flash again.',
    category: 'Firmware & Recovery',
    tags: ['unplug', 'brick', 'interrupt', 'recovery', '210d', 'crc32'],
  },
  {
    id: 'faq-8khz-reboot',
    question: 'Why didn’t my USB polling rate change immediately after toggling 8 kHz?',
    answer:
      'USB descriptor polling intervals are negotiated when the keyboard enumerates with your PC. After applying a 1 kHz / 8 kHz change, unplug/replug or reboot the keyboard for the OS to pick up the new interval.',
    category: 'Performance',
    tags: ['polling', '8khz', '1khz', 'reboot', 'usb'],
  },
];

export interface GlossaryTerm {
  readonly term: string;
  readonly short: string;
  readonly definition: string;
  readonly category: HelpSectionCategory;
}

export const HELP_GLOSSARY: readonly GlossaryTerm[] = [
  {
    term: 'Actuation Point',
    short: 'AP',
    definition: 'Press depth in millimeters (0.10–4.00 mm) where a magnetic switch registers as pressed.',
    category: 'Performance',
  },
  {
    term: 'Rapid Trigger',
    short: 'RT',
    definition: 'Dynamic reset/re-actuation based on relative upward/downward movement instead of a fixed release point.',
    category: 'Performance',
  },
  {
    term: 'Continuous Rapid Trigger',
    short: 'CRT',
    definition: 'Keeps Rapid Trigger active even above the initial actuation point until the key fully returns to rest.',
    category: 'Performance',
  },
  {
    term: 'Rappy Snappy',
    short: 'RS',
    definition: 'Pairs two keys so whichever key is pressed deeper wins in real time.',
    category: 'Advanced Keys',
  },
  {
    term: 'SOCD / Null Bind',
    short: 'SOCD',
    definition: 'Simultaneous Opposite Cardinal Directions resolver (Last Input, Priority, or Neutral) for crisp strafing.',
    category: 'Advanced Keys',
  },
  {
    term: 'Dynamic Keystroke',
    short: 'DKS',
    definition: 'Binds up to 4 actions across shallow press, bottom-out, shallow release, and top release on one key.',
    category: 'Advanced Keys',
  },
  {
    term: 'Mod-Tap',
    short: 'MT',
    definition: 'Outputs one keycode on a quick tap and a second keycode (typically a modifier) when held past the tapping term.',
    category: 'Advanced Keys',
  },
  {
    term: 'Toggle Key',
    short: 'TGL',
    definition: 'Latches a key in the held-down state on press and releases it on the next press.',
    category: 'Advanced Keys',
  },
  {
    term: 'Real Tachyon Mode',
    short: 'Tachyon',
    definition: 'Halts continuous SPI RGB animation frames to minimize scan-loop jitter while keeping static LEDs and LeiifaMLv2 event indicators crisp.',
    category: 'Lighting',
  },
  {
    term: 'DuckBread IAP',
    short: '373B:210D',
    definition: 'The factory 32 KB USB HID bootloader at 0x08000000 that flashes verified app images to 0x08010000.',
    category: 'Firmware & Recovery',
  },
];

export interface HelpSearchResult {
  readonly sections: readonly HelpGuideSection[];
  readonly faq: readonly HelpFaqItem[];
  readonly glossary: readonly GlossaryTerm[];
}

export function searchHelpContent(query: string): HelpSearchResult {
  const q = query.trim().toLowerCase();
  if (!q) {
    return { sections: HELP_SECTIONS, faq: HELP_FAQ, glossary: HELP_GLOSSARY };
  }
  const sections = HELP_SECTIONS.filter(
    (s) =>
      s.title.toLowerCase().includes(q) ||
      s.summary.toLowerCase().includes(q) ||
      s.category.toLowerCase().includes(q) ||
      s.bullets.some((b) => b.toLowerCase().includes(q)) ||
      s.tags.some((t) => t.includes(q)),
  );
  const faq = HELP_FAQ.filter(
    (f) =>
      f.question.toLowerCase().includes(q) ||
      f.answer.toLowerCase().includes(q) ||
      f.category.toLowerCase().includes(q) ||
      f.tags.some((t) => t.includes(q)),
  );
  const glossary = HELP_GLOSSARY.filter(
    (g) =>
      g.term.toLowerCase().includes(q) ||
      g.short.toLowerCase().includes(q) ||
      g.definition.toLowerCase().includes(q) ||
      g.category.toLowerCase().includes(q),
  );
  return { sections, faq, glossary };
}
