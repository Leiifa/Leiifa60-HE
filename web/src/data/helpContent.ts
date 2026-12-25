import type { IconName } from '../components/Icon';

/**
 * Plain-English help sections, inline "?" popovers, FAQ, WebHID/Linux udev/BOOT0 recovery
 * guides, and feature glossary for Leiifa60 HE Web.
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
  | 'antiTouch'
  | 'tournamentSafe'
  | 'hyperTachyon'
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
    title: 'Actuation point',
    paragraphs: [
      'Sets how far a key must travel before it registers.',
      'Use 0.30 to 1.00 mm for fast gaming response, or 1.20 to 2.00 mm for everyday typing.',
    ],
  },
  rapidTrigger: {
    id: 'rapidTrigger',
    title: 'Rapid Trigger',
    paragraphs: [
      'Resets a key as soon as your finger lifts and triggers it again as soon as you press down.',
      'Works best on movement keys like WASD. Leave it off on keys where your fingers rest.',
    ],
  },
  rtSensitivity: {
    id: 'rtSensitivity',
    title: 'Rapid Trigger sensitivity',
    paragraphs: [
      'Sets the distance a key must lift to release and press down to trigger again after crossing its actuation point, in native 0.01 mm steps (0.005 mm wire resolution on v2.15+).',
      '0.05 to 0.10 mm is the esports sweet spot for instant counter-strafes and osu! streams with zero chatter.',
    ],
  },
  rtSplit: {
    id: 'rtSplit',
    title: 'Split press and release',
    paragraphs: [
      'Sets separate travel distances for pressing down and lifting up.',
      'A slightly larger release distance reduces accidental resets while holding a key.',
    ],
  },
  deadzone: {
    id: 'deadzone',
    title: 'Deadzones',
    paragraphs: [
      'Ignores tiny movement at the top and bottom of key travel to filter out light touches and bottom-out wobble.',
      'Raise the top deadzone to stop accidental touches, or raise the bottom deadzone to stop chatter at full press.',
    ],
  },
  continuousRt: {
    id: 'continuousRt',
    title: 'Continuous Rapid Trigger',
    paragraphs: [
      'Keeps Rapid Trigger active until a key fully returns to rest at 0.00 mm instead of stopping above the actuation point.',
      'Turn this on for fast counter-strafing and rapid repeat presses.',
    ],
  },
  antiTouch: {
    id: 'antiTouch',
    title: 'Anti-accidental touch',
    paragraphs: [
      'OFF keeps a true smooth 0.10 mm gaming response with zero deadzone cliff.',
      'ON adds a light ~0.16 mm rest shield so resting fingers or casual typing will not misfire.',
    ],
  },
  tournamentSafe: {
    id: 'tournamentSafe',
    title: 'Tournament Safe Mode',
    paragraphs: [
      'Enforces strict 1-key-to-1-action compliance for CS2, Valorant (Vanguard), and FACEIT without deleting your saved bindings.',
      'Hardware-bypasses SOCD Null-Bind, Macros, and multi-action DKS while keeping Rapid Trigger, 8,000 Hz USB polling, and Tachyon 2.0 active.',
    ],
  },
  hyperTachyon: {
    id: 'hyperTachyon',
    title: 'Tachyon 2.0',
    paragraphs: [
      'Activates automatically when Tachyon Mode is ON (Static RGB stays lit for dark rooms).',
      'Overclocks up to 8 chosen keys across at most 4 hardware muxes (~27.1 kHz for 1 key, ~19.2 kHz for osu! 2K, ~14.7 kHz for WASD; normal full-board scan is ~5.25 kHz).',
    ],
  },
  visualFeedback: {
    id: 'visualFeedback',
    title: 'Live key travel',
    paragraphs: [
      'Shows live press depth for each key directly from the magnetic key sensors.',
      'The meter lights up as a key crosses its actuation line so you can verify your depth setting.',
    ],
  },
  switchSelector: {
    id: 'switchSelector',
    title: 'Switch model and travel',
    paragraphs: [
      'Matches each key to the physical travel of its installed magnetic switch at 3.4 mm, 3.5 mm, or 4.0 mm.',
      'Accurate switch travel keeps every millimeter slider matched to the real key travel.',
    ],
  },
  calibration: {
    id: 'calibration',
    title: 'Switch calibration',
    paragraphs: [
      'Measures the resting and bottom-out magnetic range of each switch so millimeter readings stay accurate.',
      'Press each highlighted key firmly to the bottom 2 or 3 times until it turns green, then save.',
    ],
  },
  layeredRgb: {
    id: 'layeredRgb',
    title: 'Layered lighting',
    paragraphs: [
      'Combines a base layer with up to 4 effect layers, including live Rapid Trigger depth glow.',
      'Start with a preset or adjust each layer speed, direction, blend mode, opacity, and colors.',
    ],
  },
  lightingIndicators: {
    id: 'lightingIndicators',
    title: 'Caps Lock and Fn indicators',
    paragraphs: [
      'Lights Caps Lock when active on your computer, and highlights mapped keys while you hold Fn 1, Fn 2, or Fn 3.',
      'Pick one color per layer or turn on Smart Groups to color navigation, F-keys, media, and profile keys separately.',
    ],
  },
  tachyonMode: {
    id: 'tachyonMode',
    title: 'Tachyon Mode',
    paragraphs: [
      'Pauses animated LED updates on the keyboard for minimum timing jitter while keeping static RGB lit for dark rooms.',
      'Automatically activates Tachyon 2.0 priority key scanning (~14.7–27.1 kHz) when enabled in Actuation. Turn on Show in Tachyon Mode to keep Caps Lock and Fn indicators active.',
    ],
  },
  brightnessCap: {
    id: 'brightnessCap',
    title: 'LED brightness cap',
    paragraphs: [
      'Limits global brightness to 70% by default to keep USB power steady on hubs and long cables.',
      'Unlock 100% only on a direct motherboard USB-C port. Switch back to 70% if LEDs flicker.',
    ],
  },
  customProfiles: {
    id: 'customProfiles',
    title: 'Onboard profiles',
    paragraphs: [
      'Saves 4 complete setups in onboard memory. Each profile stores its own actuation, Rapid Trigger, keymap, advanced keys, macros, and gamepad bindings.',
      'Switch profiles at any time, copy one profile to another slot, or reset a profile to defaults.',
    ],
  },
  customLayers: {
    id: 'customLayers',
    title: 'Keymap layers',
    paragraphs: [
      'Use Main Layer for everyday typing and up to 3 Fn layers for arrows, F-keys, media keys, and profile switches.',
      'Transparent keys on an Fn layer pass through to the Main Layer key underneath.',
    ],
  },
  remap: {
    id: 'remap',
    title: 'Key remapping',
    paragraphs: [
      'Reassign any key across 4 layers by clicking or dragging keycodes from the palette, or by applying a layout preset.',
      'Edits stay in your draft until you review and save them to the keyboard.',
    ],
  },
  macros: {
    id: 'macros',
    title: 'Onboard macros',
    paragraphs: [
      'Records timed sequences of key presses, releases, and delays using a 128-step onboard memory pool.',
      'Record live from your keyboard or add steps by hand, then bind the macro to any key.',
    ],
  },
  advanced: {
    id: 'advanced',
    title: 'Advanced keys',
    paragraphs: [
      'Configures Rappy Snappy, Snappy Tappy SOCD, Dynamic Keystroke, Mod-Tap, and Toggle Key across 32 slots per profile.',
      'Bind actions to press depth, short tap versus hold, or opposing key pairs.',
    ],
  },
  gamepadAnalog: {
    id: 'gamepadAnalog',
    title: 'Analog gamepad',
    paragraphs: [
      'Maps magnetic key travel to Xbox controller sticks and analog triggers for gradual steering, walking, and throttle control.',
      'Shape the sensitivity with the 4-point curve editor and test live movement in the virtual controller preview.',
    ],
  },
  pollingRate: {
    id: 'pollingRate',
    title: 'USB polling rate',
    paragraphs: [
      'Use 8,000 Hz at 0.125 ms for lowest input latency, or 1,000 Hz at 1.0 ms for BIOS menus and KVM switches.',
      'Reboot the keyboard after changing this option so your computer applies the new USB rate.',
    ],
  },
  backups: {
    id: 'backups',
    title: '4-profile backups',
    paragraphs: [
      'Exports all 4 onboard profiles, hardware options, lighting, macros, nicknames, and switch travel settings into one JSON file.',
      'Importing a backup loads the active profile into your draft for review, or restores all 4 profiles at once.',
    ],
  },
  firmwareUpdater: {
    id: 'firmwareUpdater',
    title: 'Firmware updater',
    paragraphs: [
      'Upgrades MAD60 HE V2 from Stock HE 1.01 to LeiifaMLv2 v2.14, updates LeiifaMLv2 builds, or reverts to your verified Stock HE 1.01 file.',
      'Leiifa60 HE Web checks every file locally before writing. The 32 KB factory recovery memory is never erased.',
    ],
  },
};

export type HelpSectionCategory =
  | 'Performance'
  | 'Lighting'
  | 'Remap & macros'
  | 'Advanced keys'
  | 'Browser & USB'
  | 'Firmware & recovery';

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
    title: 'Actuation and Rapid Trigger',
    category: 'Performance',
    icon: 'rapid',
    summary: 'Set press depth, instant reset sensitivity, Continuous Rapid Trigger, and 4 onboard profiles.',
    bullets: [
      'Actuation point sets how far a key must travel to register. Use 1.20 to 2.00 mm for typing, or 0.30 to 1.00 mm for fast gaming response.',
      'Rapid Trigger releases a key as soon as your finger lifts and triggers again as soon as you press down. This helps with counter-strafing on WASD.',
      'Continuous Rapid Trigger keeps Rapid Trigger active until the key fully returns to rest at 0.00 mm.',
      'False-touch prevention adds a smooth top rest shield (~0.15–0.18 mm) for heavy fingers or typing; leave it OFF for true 0.10 mm gaming response.',
      'Hyper-Tachyon priority keys boost up to 8 chosen keys (such as WASD or osu! pairs) to ~12–21 kHz automatically whenever Tachyon Mode is ON.',
      'Edits stay in your draft until you review the list and click Confirm and save. Ctrl+Z and Ctrl+Y undo and redo any draft edit.',
    ],
    tags: ['actuation', 'rapid trigger', 'continuous rt', 'deadzone', 'profiles', 'wasd', 'draft'],
  },
  {
    id: 'switches-calibration',
    title: 'Switch travel and calibration',
    category: 'Performance',
    icon: 'switch',
    summary: 'Match mixed magnetic switches at 3.4, 3.5, or 4.0 mm and calibrate key travel range.',
    bullets: [
      'Assign each key its real switch travel at 3.4 mm, 3.5 mm, or 4.0 mm so millimeter controls match the switch installed. On LeiifaMLv2 v2.10 and newer, switch types also sync to onboard memory.',
      'Run guided calibration after swapping switches or when keys are flagged. Press each amber key firmly to the bottom 2 or 3 times until it turns green, then click Finish and save.',
      'During web calibration, Leiifa60 HE Web blocks normal typing in the browser tab. Operating system shortcuts like the Windows key and Alt+Tab still go to your OS, so press Windows briefly by itself or calibrate swapped keys individually.',
    ],
    tags: ['switch', 'travel', '3.4', '3.5', '4.0', 'calibration', '0xe8', '0xe9', 'swapped'],
  },
  {
    id: 'lighting-tachyon',
    title: 'Layered lighting, indicators, and Tachyon Mode',
    category: 'Lighting',
    icon: 'lighting',
    summary: 'Combine a base layer with 4 effect layers, configure Caps Lock and Fn indicators, or turn on Tachyon Mode.',
    bullets: [
      'Combine a Base layer using Off, Solid, Gradient, or Per-Key Paint with up to 4 effect layers, including Live RT Depth Glow, Rainbow Wave, Breathing, Reactive Fade, and Shockwave Ripple.',
      'LeiifaMLv2 indicators light Caps Lock when active and highlight mapped keys while you hold Fn 1, Fn 2, or Fn 3. Pick one color per layer or enable Smart Groups for navigation, F-keys, media, and system keys.',
      'Tachyon Mode pauses animated LED updates to minimize scan timing jitter. Static lighting stays lit, and turning on Show in Tachyon Mode keeps Caps Lock and Fn indicators working.',
      'Global brightness caps at 70% by default to protect USB 5 V power on hubs and long cables. Unlock 100% only on a direct high-power USB-C port.',
    ],
    tags: ['rgb', 'lighting', 'indicators', 'caps lock', 'fn', 'tachyon', 'brightness', '70%', '100%'],
  },
  {
    id: 'remap-macros-gamepad',
    title: 'Key remap, macros, and analog gamepad',
    category: 'Remap & macros',
    icon: 'remap',
    summary: 'Edit 4 keymap layers, build timed macros in 128 onboard steps, or map Xbox analog sticks.',
    bullets: [
      'Use Main Layer for normal typing and Fn layers 1 to 3 for arrows, F-keys, media controls, and profile switches. Transparent keys pass through to Main Layer.',
      'Apply layout presets like Default, Function, Dvorak, Colemak, Workman, 1337, or ABC, or drag keycodes directly onto keycaps.',
      'Record timed macros live from your keyboard or add Press, Release, Tap, and delay steps manually inside the 128-step onboard pool.',
      'Analog gamepad maps magnetic key depth to Xbox left stick, right stick, and LT or RT triggers. Use the 4-point curve editor to shape sensitivity.',
    ],
    tags: ['remap', 'layers', 'fn', 'macros', '128', 'gamepad', 'xbox', 'xinput', 'curve', 'analog'],
  },
  {
    id: 'advanced-keys-guide',
    title: 'Advanced keys',
    category: 'Advanced keys',
    icon: 'advanced',
    summary: 'Set up Rappy Snappy, Snappy Tappy SOCD, Dynamic Keystroke, Mod-Tap, and Toggle Key.',
    bullets: [
      'Rappy Snappy compares two opposing keys live and activates whichever key you press deeper.',
      'Snappy Tappy resolves opposing keys like A and D using Last Input, Key 1 Wins, Key 2 Wins, or Neutral.',
      'Dynamic Keystroke binds up to 4 actions across shallow press, bottom-out, shallow release, and full release on one key.',
      'Mod-Tap sends one key on a quick tap and a second key when held. Toggle Key holds a key down on tap and releases it on the next tap.',
    ],
    tags: ['advanced', 'rs', 'rappy snappy', 'socd', 'null bind', 'dks', 'mt', 'mod tap', 'toggle', 'tgl'],
  },
  {
    id: 'webhid-linux-udev',
    title: 'Browser requirements and Linux setup',
    category: 'Browser & USB',
    icon: 'keyboard',
    summary: 'Connect over Chromium WebHID with no install, plus one-line Linux udev permissions.',
    bullets: [
      'WebHID requires a Chromium desktop browser such as Chrome, Edge, Opera, or Brave over HTTPS or localhost. Firefox and Safari do not support WebHID.',
      'Each firmware mode uses its own USB ID, so your browser asks you to pick MAD60 HE V2 once when switching into firmware update mode.',
      'Close the desktop Leiifa60 HE app, madctl, and any other keyboard web configurator before connecting so nothing blocks USB access.',
      'On Linux, install the udev rule below and replug USB-C so Chromium can access MAD60 HE V2 without root:',
    ],
    codeBlock: {
      label: 'Linux udev rule (VID 373B)',
      code: HELP_LINUX_UDEV_INSTALL_CMD,
    },
    tags: ['webhid', 'chrome', 'edge', 'firefox', 'safari', 'linux', 'udev', '373b', 'permissions', 'hidraw'],
  },
  {
    id: 'firmware-recovery',
    title: 'Firmware safety, backups, and BOOT0 recovery',
    category: 'Firmware & recovery',
    icon: 'warning',
    summary: 'How verified flashing protects MAD60 HE V2, plus hardware BOOT0 recovery.',
    bullets: [
      'Leiifa60 HE Web verifies every firmware file locally before erasing anything. It checks hardware IDs, file checksum, load address, fault handlers, and the built-in integrity check.',
      'The 32 KB factory recovery bootloader is never erased or overwritten. If your cable unplugs mid-flash, MAD60 HE V2 stays in recovery mode so you can reconnect and flash again.',
      'Before upgrading from Stock HE 1.01, save your stock-default.json settings backup and download the official Stock HE 1.01 file from ATK if you want a quick revert path.',
      'For last-resort hardware recovery using BOOT0, unplug USB-C, hold the BOOT0 pad on the board while plugging USB-C back in, and restore with Artery ISP or madctl.',
    ],
    tags: ['firmware', 'flash', 'iap', '210d', 'boot0', 'dfu', '2e3c', 'df11', 'recovery', 'brick', 'stock', 'v2.14', 'leiifamlv2'],
  },
  {
    id: 'native-desktop-app',
    title: 'Native desktop app',
    category: 'Browser & USB',
    icon: 'doc',
    summary: 'Use leiifa60-he.exe when you want offline flashing or access outside Chromium.',
    bullets: [
      'Leiifa60 HE Web includes full LeiifaMLv2 v2.14 configuration, Stock HE 1.01 backup and restore, and verified browser flashing.',
      'The native Windows app leiifa60-he.exe and the madctl CLI use the same protocol and JSON backup format while working completely offline.',
      'Every 4-profile LeiifaMLv2 backup and Stock HE 1.01 backup exported here works directly in the desktop app.',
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
    question: 'Does this work with MAD60 HE V1 keyboards?',
    answer:
      'No. Leiifa60 HE Web supports only the MAD60 HE V2. MAD60 HE V1 USB IDs are blocked in device detection and firmware verification to protect your keyboard.',
    category: 'Firmware & recovery',
    tags: ['v1', 'v2', 'compatibility', 'blocked', 'pid'],
  },
  {
    id: 'faq-browser-picker-twice',
    question: 'Why does Chrome ask me to pick the keyboard again during a firmware update?',
    answer:
      'Browsers grant WebHID access separately for each USB Product ID. When MAD60 HE V2 reboots from Stock HE 1.01 or LeiifaMLv2 into recovery mode, it appears under a new USB ID, so Chrome asks for one click to approve it.',
    category: 'Browser & USB',
    tags: ['webhid', 'picker', 'bootloader', '210d', 'permission'],
  },
  {
    id: 'faq-stock-bin-not-bundled',
    question: 'Why do I download the Stock HE 1.01 file separately?',
    answer:
      'Leiifa60 HE Web does not redistribute proprietary factory firmware. Instead, it links to ATK official hosting and checks your downloaded file SHA-256 and integrity locally in your browser before flashing.',
    category: 'Firmware & recovery',
    tags: ['stock', 'bin', 'cdn', 'sha256', 'revert'],
  },
  {
    id: 'faq-chip-vs-local',
    question: 'Which settings live on the keyboard versus in my browser?',
    answer:
      'All 4 profiles, actuation, Rapid Trigger, keymaps, advanced keys, macros, analog gamepad settings, lighting layers, indicators, switch types, Tachyon Mode, and USB polling rate save directly to onboard keyboard memory. Profile nicknames, icons, accent color, and Black or White frame finish stay in browser storage and are included in JSON backups.',
    category: 'Performance',
    tags: ['storage', 'localstorage', 'flash', 'eeprom', 'nicknames', 'backup'],
  },
  {
    id: 'faq-unplugged-mid-flash',
    question: 'What happens if USB unplugs or my browser tab closes mid-flash?',
    answer:
      'The 32 KB factory recovery bootloader is never erased, and LeiifaMLv2 v2.14 runs a built-in integrity check at startup. If flashing stops halfway, MAD60 HE V2 stays in recovery mode so you can reconnect in Firmware hub and flash again.',
    category: 'Firmware & recovery',
    tags: ['unplug', 'brick', 'interrupt', 'recovery', '210d', 'crc32'],
  },
  {
    id: 'faq-8khz-reboot',
    question: 'Why did my USB polling rate not change right away?',
    answer:
      'Your computer negotiates the USB polling rate when the keyboard connects. After saving a 1 kHz or 8 kHz change, click Reboot keyboard or replug USB-C so your OS applies the new rate.',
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
    term: 'Actuation point',
    short: 'AP',
    definition: 'Press depth from 0.10 to 4.00 mm where a magnetic switch registers a keypress.',
    category: 'Performance',
  },
  {
    term: 'Rapid Trigger',
    short: 'RT',
    definition: 'Resets and re-triggers a key based on upward and downward movement instead of a fixed release point.',
    category: 'Performance',
  },
  {
    term: 'Continuous Rapid Trigger',
    short: 'CRT',
    definition: 'Keeps Rapid Trigger active above the actuation point until the key fully returns to rest.',
    category: 'Performance',
  },
  {
    term: 'Rappy Snappy',
    short: 'RS',
    definition: 'Pairs two keys so whichever key is pressed deeper wins in real time.',
    category: 'Advanced keys',
  },
  {
    term: 'Snappy Tappy (SOCD)',
    short: 'SOCD',
    definition: 'Resolves simultaneous opposite directional keys using Last Input, Priority, or Neutral.',
    category: 'Advanced keys',
  },
  {
    term: 'Dynamic Keystroke',
    short: 'DKS',
    definition: 'Binds up to 4 actions across shallow press, bottom-out, shallow release, and top release on one key.',
    category: 'Advanced keys',
  },
  {
    term: 'Mod-Tap',
    short: 'MT',
    definition: 'Sends one key on a quick tap and a second key when held past the tapping term.',
    category: 'Advanced keys',
  },
  {
    term: 'Toggle Key',
    short: 'TGL',
    definition: 'Holds a key down on press and releases it on the next press.',
    category: 'Advanced keys',
  },
  {
    term: 'Tachyon Mode',
    short: 'Tachyon',
    definition: 'Pauses animated LED updates to reduce key scan jitter while keeping static LEDs and optional indicators active.',
    category: 'Lighting',
  },
  {
    term: 'Recovery bootloader',
    short: '373B:210D',
    definition: 'Protected 32 KB factory update mode that writes verified firmware to MAD60 HE V2.',
    category: 'Firmware & recovery',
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
