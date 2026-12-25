# Leiifa60 HE

Leiifa60 HE is an open-source firmware and configurator suite for the MADLIONS MAD60 HE V2 Hall-effect keyboard. It pairs the LeiifaMLv2 v2.15 firmware with Leiifa60 HE Web in your browser and Leiifa60 HE on Windows, with no accounts, tracking, or background services.

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/Leiifa60-HE-v2.15-Windows-x64.zip">
    <img src="https://img.shields.io/badge/Download%20Desktop%20App-Windows%20v2.15-F3D660?style=for-the-badge&logo=windows&logoColor=1A1A1A" alt="Download Desktop App v2.15 for Windows" />
  </a>
  <a href="https://keyboard.leiifa.tech">
    <img src="https://img.shields.io/badge/Open%20Web%20App-keyboard.leiifa.tech-1D222D?style=for-the-badge&logo=googlechrome&logoColor=F2F4F8" alt="Open Web App at keyboard.leiifa.tech" />
  </a>
  <a href="https://ko-fi.com/leiifa">
    <img src="https://img.shields.io/badge/Support%20on-Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=FFFFFF" alt="Support on Ko-fi" />
  </a>
</p>

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest">All Downloads and Releases</a> |
  <a href="https://keyboard.leiifa.tech">Launch Leiifa60 HE Web</a> |
  <a href="https://ko-fi.com/leiifa">Support on Ko-fi</a>
</p>

<p align="center">
  <img src="docs/screenshots/quick.png" alt="Leiifa60 HE Quick Settings" width="100%" />
</p>

## What you get

- **0.15 ms response time.** Hardware-synced 8,000 Hz USB cuts input delay from over 1.00 ms on Stock HE 1.01 down to 0.17 ms across the board, and 0.15 ms on Tachyon 2.0 keys.
- **Tachyon 2.0 priority scanning.** Boost up to 8 keybinds such as WASD or Z and X to 17,638 Hz while the full board scans at 4,543 Hz with zero crosstalk ghosting.
- **True 0.01 mm Rapid Trigger.** Adjust actuation and Continuous Rapid Trigger in 0.01 mm steps with zero chatter on 300 BPM streams, calibrated for 3.4 mm, 3.5 mm, and 4.0 mm switches.
- **One-click Tournament Safe mode.** Stay compliant in CS2 and Valorant by disabling SOCD, macros, and multi-action DKS with a single toggle while keeping Rapid Trigger and Tachyon 2.0 running.
- **4 onboard profiles, layered RGB, and analog gamepad.** Save full keymaps, 4 lighting layers, and XInput analog curves straight to the keyboard.
- **Cooler board, zero background bloat.** Runs 2.5 °C cooler between presses with instant 0 ms wake, configured offline on Windows or in your browser with no account required.

<p align="center">
  <img src="docs/screenshots/benchmark-comparison-v215.png" alt="MAD60 HE V2 v2.15 Benchmark Comparison" width="100%" />
</p>

## Quick preview

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/actuation.png" alt="Actuation Point and Live Travel Feedback" />
      <br />
      <strong>Actuation and live travel</strong><br />
      Set per-key actuation and Rapid Trigger in 0.01 mm steps with live press-depth meters and mixed 3.4, 3.5, and 4.0 mm switch profiles.
    </td>
    <td width="50%">
      <img src="docs/screenshots/lighting.png" alt="Layered Lighting Studio" />
      <br />
      <strong>Layered lighting studio</strong><br />
      Paint individual keys, stack up to 4 animated effect layers, and configure Caps Lock and Fn layer indicators.
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/general.png" alt="Settings and Firmware Manager" />
      <br />
      <strong>Settings and firmware manager</strong><br />
      Pick an accent color, switch between Black and White board themes, manage backups, and install firmware updates.
    </td>
    <td width="50%">
      <img src="docs/screenshots/help.png" alt="Built-in Guides and Help" />
      <br />
      <strong>Built-in guides</strong><br />
      Click any <code>?</code> icon for a short explanation, or read the full guides inside the app.
    </td>
  </tr>
</table>

## Compatibility and safety

> [!CAUTION]
> **MAD60 HE V2 only.** Do not flash LeiifaMLv2 onto a MAD60 HE V1 or any other keyboard. Both Leiifa60 HE and Leiifa60 HE Web block V1 USB device IDs before flashing starts.

- **Factory recovery stays untouched.** LeiifaMLv2 installs only into the application partition at `0x08010000`. It never erases or modifies the original 32 KB factory recovery bootloader.
- **Offline checks run before every flash.** Both apps verify the firmware checksum, header, size limits, and CRC32 integrity offline before sending data. They also check laptop battery power and block system or browser sleep during an update.

> [!WARNING]
> **Reverting to Stock HE 1.01 requires your own firmware copy.** This repository does not redistribute proprietary MADLIONS firmware files. Before upgrading, export `stock-default.json` and keep your official Stock `.bin` file so you can restore Stock HE 1.01 later.

## Getting started

### Leiifa60 HE Web on Windows, Linux, and macOS

1. Close `hub.f.gg` and `leiifa60-he.exe` so only one program accesses the keyboard over USB.
2. On Linux, open [keyboard.leiifa.tech](https://keyboard.leiifa.tech), click the Linux USB help link on the landing screen, and run the single `udev` command for vendor ID `373b`. Unplug and reconnect the keyboard once after running it.
3. Open [keyboard.leiifa.tech](https://keyboard.leiifa.tech) in Chrome, Edge, Brave, or Opera. Firefox and Safari do not support WebHID.
4. Plug in your MAD60 HE V2, click **Connect Keyboard**, pick the keyboard in the browser popup, and click **Connect**.

### Leiifa60 HE on Windows

1. Click the **Download Desktop App** badge at the top of this page, or download `Leiifa60-HE-v2.15-Windows-x64.zip` from the [Latest Release](https://github.com/Leiifa/Leiifa60-HE/releases/latest) page.
2. Right-click the `.zip` file, click **Extract All...**, and unpack it to a regular folder such as Documents or Desktop. LeiifaMLv2 v2.15 is bundled inside `leiifa60-he.exe`.
3. Close `hub.f.gg` and `keyboard.leiifa.tech`, plug in your MAD60 HE V2, and launch `leiifa60-he.exe`. If Windows shows a SmartScreen prompt, click **More info**, then click **Run anyway**.

### Upgrade to LeiifaMLv2 v2.15

Upgrading takes about 10 seconds inside either app. Upgrading from v2.14 keeps all saved profiles and calibration intact.

1. Open **Setup** in the left sidebar, then click **Firmware**.
2. Click the backup button to save `stock-default.json` before upgrading from Stock HE 1.01.
3. Click **Upgrade to LeiifaMLv2 v2.15**. Both apps bundle and verify the firmware offline.
4. Wait about 10 seconds without unplugging the cable. In Leiifa60 HE Web, re-select the keyboard in the browser popup when it enters Bootloader mode and once more after it restarts.
5. If a cable disconnects mid-update, the keyboard stays in factory recovery mode under USB ID `373B:210D`. Reconnect in either app and run the flash again.

---

## Technical reference

- [v2.15 architecture and verification](docs/technical-v215.md)
- [Performance and calibration](docs/performance.md)
- [Lighting](docs/lighting.md)
- [Keymap and macros](docs/keymap-and-macros.md)
- [Advanced keys and other settings](docs/advanced-keys-and-other.md)

## Build from source

### Desktop app and CLI in Rust on Windows x64

Building requires Rust edition 2024. Release builds of the GPUI desktop app require `fxc.exe` via `GPUI_FXC_PATH` to compile DirectX shaders. Debug builds compile without `fxc.exe`.

The `madctl` command-line tool includes `madctl overlay`, which starts a local OBS browser-source key overlay and browser configuration page on Windows.

```powershell
# Run the desktop app in debug mode
cargo run --features leiifa --bin leiifa60-he

# Build the release desktop app and madctl CLI
cargo build --release --features leiifa --bin leiifa60-he --bin madctl

# Run all 96 Rust tests
cargo test --features leiifa
```

### Leiifa60 HE Web with React 19, TypeScript, Vite, and Tailwind v4

```powershell
cd web
npm install
npm run dev      # local dev server
npm test         # 82 unit tests
npm run build    # production bundle in web/dist/
```

### LeiifaMLv2 firmware with PlatformIO

```powershell
cd firmware/libhmk
python setup.py -k mad60he-v2   # generates gitignored platformio.ini
pio run -e mad60he-v2
```

The repository includes a pre-verified LeiifaMLv2 v2.15 IAP binary at `firmware/builds/mad60he-v2-stage4-rgb-iap.bin` with an exact size of 78,878 B. Both `leiifa60-he.exe` and `web/public/firmware/` bundle this binary.

## Repository layout

```text
├── src/                  # Rust core library, madctl CLI with OBS overlay, and GPUI desktop app
├── web/                  # Leiifa60 HE Web configurator hosted at keyboard.leiifa.tech
├── firmware/
│   ├── libhmk/           # LeiifaMLv2 AT32F405 Hall-effect and layered RGB firmware
│   └── builds/           # Pre-verified LeiifaMLv2 v2.15 IAP firmware binary (78,878 B)
├── docs/                 # Technical reference, user guides, and screenshots
├── research/             # Hardware notes, pinouts, and benchmark logs
└── tools/                # Offline firmware verifier and calibration scripts
```

## Contributing

Small, focused bug fixes are the easiest to review and merge. Open an issue before starting large changes so we can agree on the scope.

- Run `cargo test --features leiifa` for Rust changes.
- Run `npm test` and `npm run build` in `web/` for web changes.
- Read [v2.15 architecture and verification](docs/technical-v215.md) before modifying firmware scan or protocol code.

## License

- LeiifaMLv2 firmware in `firmware/libhmk` is licensed under GPL-3.0. See [LICENSE](firmware/libhmk/LICENSE).
- UI icons in `assets/icons` use Google Material Symbols under Apache-2.0. See [LICENSE-material-symbols.txt](assets/icons/LICENSE-material-symbols.txt).

## Credits

- Support development on [Ko-fi](https://ko-fi.com/leiifa).
- LeiifaMLv2 builds on [peppapighs/libhmk](https://github.com/peppapighs/libhmk).
- Leiifa60 HE is an independent community project with no affiliation with MADLIONS, FGG, ATK, or Wooting. Flashing third-party firmware carries hardware risk, so keep a settings backup before updating.
