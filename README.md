# Leiifa60 HE

A clean, free configurator and custom firmware for the **MADLIONS MAD60 HE V2** Hall-effect keyboard.

Use it straight in your browser with no install, or download the offline Windows app. No account required, no background bloat, and no tracking.

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/leiifa60-he.exe">
    <img src="https://img.shields.io/badge/Download%20Desktop%20App-Windows%20(.exe)-F3D660?style=for-the-badge&logo=windows&logoColor=1A1A1A" alt="Download Desktop App for Windows" />
  </a>
  <a href="https://leiifa.pages.dev">
    <img src="https://img.shields.io/badge/Open%20Web%20App-leiifa.pages.dev-1D222D?style=for-the-badge&logo=googlechrome&logoColor=F2F4F8" alt="Open Web App at leiifa.pages.dev" />
  </a>
  <a href="https://ko-fi.com/leiifa">
    <img src="https://img.shields.io/badge/Support%20on-Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=FFFFFF" alt="Support on Ko-fi" />
  </a>
</p>

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest">All Downloads &amp; Releases</a> ·
  <a href="https://leiifa.pages.dev">Launch Web Configurator</a> ·
  <a href="https://ko-fi.com/leiifa">Buy me a coffee on Ko-fi</a>
</p>

<p align="center">
  <img src="docs/screenshots/quick.png" alt="Leiifa60 HE Quick Settings" width="100%" />
</p>

---

## Pick how you want to use it

- **Web App ([leiifa.pages.dev](https://leiifa.pages.dev))**: Open it in Chrome, Edge, Brave, or Opera and plug in your keyboard. Nothing to install, and you can try the interactive Demo Mode even without plugging the board in.
- **Windows Desktop App ([Download `leiifa60-he.exe`](https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/leiifa60-he.exe))**: A single standalone `.exe` that runs 100% offline. No installer, no cloud login, and no browser tabs needed.

Both the desktop app and the web app work with the **v2.10** custom firmware and stay in sync automatically because your profiles, lighting, and switch types live right on the keyboard.

---

## What this unlocks on your MAD60 HE V2

The MAD60 HE V2 already has great hardware inside, but the factory firmware (`HE 1.01`) leaves a lot of performance on the table. Upgrading to the custom **v2.10** firmware gives you:

- **Faster, cleaner key response**: True **~8,237 Hz** Hall-effect scanning (double the stock 4,000 Hz scan rate), native 8,000 Hz USB polling, and zero deadband or 1 ms filter lag.
- **Continuous Rapid Trigger**: Keys react and reset the instant your finger moves, with optional separate press and release sensitivity.
- **Real Tachyon Mode**: Pauses animated RGB effects so the chip puts all of its focus on key input speed, while still keeping static lighting and Caps Lock / Fn indicators working.
- **4 Onboard Profiles**: Save four completely different setups directly on the keyboard and switch between them anytime.
- **Mixed-Switch Support (saved on the board in v2.10)**: If you swapped in 3.4 mm (like Geonworks Raptor HE V2 / Magnetic Jade) or 4.0 mm magnetic switches on certain keys, set them once and both Desktop and Web read the exact right millimeter depth automatically.
- **Layered RGB & Smart Indicators**: Combine a base color or per-key paint with up to 4 live effect layers (including Live RT Depth Glow), plus Caps Lock and Fn layer highlights.
- **32 Advanced Key Slots per Profile**: Rappy Snappy, SOCD (Null Bind), Dynamic Keystroke (DKS), Mod Tap, Toggle Key, and 128-node onboard macros.
- **Analog Xbox Gamepad Mode**: Map your magnetic keys to smooth analog joysticks and triggers with a custom response curve and live tester.
- **Draft-First Safety**: Edit as much as you want with full Undo/Redo (`Ctrl+Z` / `Ctrl+Y`), review a clear summary of your changes, and only write to the keyboard when you click **Save**.

---

## Stock Firmware vs. Custom Firmware (v2.10)

All MAD60 HE V2 numbers below were measured on real hardware. Wooting 60HE specs are included for reference.

<p align="center">
  <img src="docs/screenshots/benchmark-comparison.svg" alt="MAD60 HE V2 Stock vs Custom Firmware Benchmark Comparison" width="100%" />
</p>

| Feature | Stock Firmware (`HE 1.01`) | Custom Firmware (`v2.10`) | Wooting 60HE+ (`v1`) | Wooting 60HE (`v2`) |
| --- | --- | --- | --- | --- |
| **True Hall Scan Rate** | `4,000 Hz` | **`~8,237 Hz`** (2x stock) | `1,000 Hz` | `8,000 Hz` |
| **USB Polling Rate** | `8,000 Hz` (2:1) | **`8,000 Hz`** (1:1 native) | `1,000 Hz` | `8,000 Hz` |
| **Sensor Filtering** | 1.0 ms filter + deadband | **Zero deadband**, 1.47 um rest noise | Zero deadband | Zero deadband |
| **USB Jitter (SD)** | `190.6 us` | **`10.9 - 18.8 us`** (10x+ steadier) | N/A | N/A |
| **Rapid Trigger** | Standard RT | **Continuous RT** + split press/release | Continuous RT | Continuous RT |
| **Tachyon Mode** | Cosmetic flag | **Real Tachyon Mode** (pauses RGB SPI) | Tachyon Mode | Tachyon Mode |
| **Onboard Profiles** | 1 | **4 (`P1 - P4`)** | 4 | 4 |
| **Mixed-Switch Storage** | Stock only (types 10/11 buggy) | **Saved on keyboard (`v2.10`)** | Onboard | Onboard |
| **RGB Lighting** | 1 global effect | **Base + 4 Effect Layers + Smart Indicators** | Layered RGB | Layered RGB |
| **Advanced Keys** | 20 slots total | **32 slots per profile** (128 total) | RS, SOCD, DKS, MT, TGL | RS, SOCD, DKS, MT, TGL |
| **Analog Gamepad** | No | **Yes (XInput sticks & triggers)** | Yes | Yes |

---

## Quick Preview

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/actuation.png" alt="Actuation Point and Live Travel Feedback" />
      <br />
      <strong>Actuation &amp; Live Travel</strong><br />
      Set per-key actuation and Rapid Trigger with live press-depth feedback and mixed switch support (3.4 / 3.5 / 4.0 mm).
    </td>
    <td width="50%">
      <img src="docs/screenshots/lighting.png" alt="Layered Lighting Studio" />
      <br />
      <strong>Layered Lighting Studio</strong><br />
      Paint individual keys, stack up to 4 animated effect layers, and customize Caps Lock and Fn layer indicators.
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/general.png" alt="Settings and Firmware Manager" />
      <br />
      <strong>Settings &amp; Firmware Manager</strong><br />
      Pick your accent color, switch between Black and White board themes, manage backups, and update firmware safely.
    </td>
    <td width="50%">
      <img src="docs/screenshots/help.png" alt="Built-in Guides and Help" />
      <br />
      <strong>Built-in Guides</strong><br />
      Click any <code>?</code> icon for a quick explanation, or browse the built-in guides whenever you need help.
    </td>
  </tr>
</table>

---

## Compatibility & Safety

> **Important: MAD60 HE V2 only!**
> Do **not** try to flash this onto a MAD60 HE **V1** or any other keyboard. Both apps automatically block V1 USB IDs to keep your board safe.

- **Factory recovery stays untouched**: The custom firmware only installs into the app partition (`0x08010000`). The keyboard's original 32 KB factory recovery bootloader is never erased or overwritten.
- **Built-in safety checks before every flash**: Every firmware file is checked offline (checksum, header, size limits, and integrity CRC32) before flashing starts. The app also checks laptop battery/power and prevents Windows or your browser from going to sleep mid-update.
- **Want to go back to Stock later?** Proprietary MADLIONS stock firmware is not redistributed in this repo. Before upgrading from Stock, both the web and desktop apps guide you to back up your Stock settings (`stock-default.json`) and save the official Stock `.bin` from the manufacturer so you can revert and restore your original settings anytime.

---

## Getting Started

### Option 1: Web App (Fastest)
1. Open **[https://leiifa.pages.dev](https://leiifa.pages.dev)** in Chrome, Edge, Brave, or Opera.
2. Click **Connect Keyboard** and pick your MAD60 HE V2 in the browser popup.
3. If you are still on Stock `HE 1.01`, follow the guided **Firmware Hub** steps to back up your settings and upgrade to **Custom `v2.10`**.

*(Linux users: click the Linux USB permissions link in the app to copy the one-line `udev` rule for vendor ID `373b`.)*

### Option 2: Windows Desktop App (100% Offline)
1. Download **`leiifa60-he.exe`** from the **[Latest Release](https://github.com/Leiifa/Leiifa60-HE/releases/latest)**.
2. Double-click `leiifa60-he.exe` (no installation needed).
3. Plug in your MAD60 HE V2. Close any browser tab using the keyboard so the two apps do not fight over USB.

---

## Building from Source (For Developers)

### Desktop App & CLI (Rust, Windows x64)
Requires Rust (edition 2024). Release builds of the GPUI app need `fxc.exe` (`GPUI_FXC_PATH`) for DirectX shaders; debug builds work out of the box.

```powershell
# Run the desktop app in debug mode
cargo run --features leiifa --bin leiifa60-he

# Build release desktop app and CLI
cargo build --release --features leiifa --bin leiifa60-he --bin madctl

# Run all 80 Rust tests
cargo test --all-targets
```

### Web App (React 19 + TypeScript + Vite + Tailwind v4)

```powershell
cd web
npm install
npm run dev      # local dev server
npm test         # 72 unit tests
npm run build    # production bundle in web/dist/
```

### Custom Firmware (`firmware/libhmk`, PlatformIO)

```powershell
cd firmware/libhmk
pio run -e mad60he-v2
```

A pre-verified **v2.10** IAP image is already included at `firmware/builds/mad60he-v2-stage4-rgb-iap.bin` and bundled into `web/public/firmware/`.

---

## Repo Layout

```text
├── src/                  # Rust core library, madctl CLI, and native GPUI desktop app
├── web/                  # Browser WebHID studio hosted at leiifa.pages.dev
├── firmware/
│   ├── libhmk/           # Custom AT32F405 8.2 kHz Hall-effect & layered RGB firmware
│   └── builds/           # Pre-verified custom v2.10 IAP firmware binary
├── docs/                 # Plain-English guides, roadmap, and screenshots
├── research/             # Hardware notes, pinouts, and benchmark results
└── tools/                # Offline firmware verifier and calibration scripts
```

---

## Support & Credits

If this project made your MAD60 HE V2 feel better to use and you want to support my work:

- **Ko-fi**: [https://ko-fi.com/leiifa](https://ko-fi.com/leiifa)

Credits and disclaimer:
- Custom firmware builds on [**peppapighs/libhmk**](https://github.com/peppapighs/libhmk) (GPL-3.0, see [`firmware/libhmk/LICENSE`](firmware/libhmk/LICENSE)).
- UI icons include Google **Material Symbols** (Apache-2.0, see [`assets/icons/LICENSE-material-symbols.txt`](assets/icons/LICENSE-material-symbols.txt)).
- Leiifa60 HE is an independent community project and is not affiliated with MADLIONS, FGG, ATK, or Wooting. Flashing custom firmware always carries some hardware risk, so please keep a backup and use at your own discretion.
