# Leiifa60 HE

Leiifa60 HE is an open-source firmware and configurator suite for the MADLIONS MAD60 HE V2 Hall-effect keyboard. It pairs the LeiifaMLv2 firmware with Leiifa60 HE Web in your browser and Leiifa60 HE on Windows. Neither app requires an account, tracking, or background services.

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/Leiifa60-HE-v2.14-Windows-x64.zip">
    <img src="https://img.shields.io/badge/Download%20Desktop%20App-Windows%20(.zip)-F3D660?style=for-the-badge&logo=windows&logoColor=1A1A1A" alt="Download Desktop App for Windows (ZIP)" />
  </a>
  <a href="https://keyboard.leiifa.tech">
    <img src="https://img.shields.io/badge/Open%20Web%20App-keyboard.leiifa.tech-1D222D?style=for-the-badge&logo=googlechrome&logoColor=F2F4F8" alt="Open Web App at keyboard.leiifa.tech" />
  </a>
  <a href="https://ko-fi.com/leiifa">
    <img src="https://img.shields.io/badge/Support%20on-Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=FFFFFF" alt="Support on Ko-fi" />
  </a>
</p>

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest">All Downloads &amp; Releases</a> |
  <a href="https://keyboard.leiifa.tech">Launch Leiifa60 HE Web</a> |
  <a href="https://ko-fi.com/leiifa">Support on Ko-fi</a>
</p>

<p align="center">
  <img src="docs/screenshots/quick.png" alt="Leiifa60 HE Quick Settings" width="100%" />
</p>

---

## Choose an app

- **Leiifa60 HE Web runs in the browser on Windows, Linux, and macOS.** Open [keyboard.leiifa.tech](https://keyboard.leiifa.tech) in Chrome, Edge, Brave, or Opera and connect your MAD60 HE V2. It requires no installation, includes every setting available in the Windows app, and offers a Demo Mode that works without a connected keyboard.
- **Leiifa60 HE runs offline on 64-bit Windows 10 and 11.** Download [`Leiifa60-HE-v2.14-Windows-x64.zip`](https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/Leiifa60-HE-v2.14-Windows-x64.zip). The portable archive embeds the verified LeiifaMLv2 v2.14 firmware inside `leiifa60-he.exe`, includes local help guides, and checks GitHub for updates only when you request a check.

Linux and macOS users should use Leiifa60 HE Web in a Chromium browser because the native desktop app builds for Windows only.

Both apps work with LeiifaMLv2 v2.14. They read your profiles, lighting, and switch types straight from the onboard memory on the MAD60 HE V2.

---

## Why replace Stock HE 1.01

The MAD60 HE V2 has a 196 MHz Cortex-M4F microcontroller and a native High-Speed USB controller. Hardware benchmarks and firmware inspection on the board show five limits in the factory Stock HE 1.01 firmware:

- **USB repeats stale scans.** Stock HE 1.01 sends USB packets at 8,000 Hz, but it scans the magnetic switches at 4,000 Hz. Half of its USB reports repeat the previous scan, and the firmware adds a 1 ms filter and deadband to every key.
- **USB timing has high jitter.** Measured USB jitter on Stock HE 1.01 is 190.6 us, with spikes up to 4,215 us.
- **Competitive Mode does not alter scanning.** Turning on Competitive Mode in `hub.f.gg` flips a software flag so the site unlocks 0.01 mm sliders. Stock HE 1.01 still clamps Rapid Trigger to 0.02 mm across most of the keystroke.
- **Switch support is locked and incomplete.** The `hub.f.gg` site locks the board to 3.5 mm switches even if you install 3.4 mm or 4.0 mm switches. Switch slots 10 and 11 in Stock HE 1.01 have uninitialized calibration tables, so assigning either slot stops the key from registering.
- **Onboard storage and controls are limited.** Stock HE 1.01 stores 1 onboard profile, lacks Continuous Rapid Trigger, runs 1 global lighting effect, has no analog gamepad mode, and has received no updates past version 1.01.

---

## Stock HE 1.01 versus LeiifaMLv2 v2.14

Hardware benchmarks in `research/benchmarks/*.json` were captured on MAD60 HE V2 hardware through v2.13, and v2.14 builds on that same 28 MHz in-spec ADC baseline with SRAM execution and Hyper-Tachyon priority scanning. Published Wooting 60HE specifications appear below for reference.

<p align="center">
  <img src="docs/screenshots/benchmark-comparison.svg" alt="MAD60 HE V2 Hardware Benchmarks: Stock HE 1.01 vs LeiifaMLv2" width="100%" />
</p>

| Capability | Stock HE 1.01 | LeiifaMLv2 v2.14 | Wooting 60HE+ v1 | Wooting 60HE v2 |
| :--- | :--- | :--- | :--- | :--- |
| Hall scan pipeline | 4,000 Hz, ADC overclocked | ~4.55 kHz full-board (`16 us` full-fidelity mux settling) + **Hyper-Tachyon 12–21 kHz** on up to 8 priority keys, SRAM `.ramfunc` scan & leaf DMA ISR, 28 MHz in-spec ADC | 1,000 Hz | 8,000 Hz |
| USB polling rate | 8,000 Hz, 2:1 repeat | 8,000 Hz native High-Speed, 0 timer IRQs, 0 ns active-burst wake-up delay | 1,000 Hz | 8,000 Hz |
| USB jitter and max spike | 190.6 us jitter, 4,215 us max spike | 6.9 to 8.2 us jitter, 456 to 488 us max spike (v2.13 hardware benchmark) | N/A | N/A |
| Power and thermals | 100% busy loop, RGB always active | 1.2 V at 168 MHz, `__WFI()` sleep with 10 ms grace and 2 ms PC-sleep wake, idle-zero RGB, hardware LED shutdown, live chip temperature monitoring | Standard | Standard |
| Filter delay and rest noise | 1,000 us filter plus deadband | Smooth zero-cliff `0.10 mm` gaming gate + toggleable False-Touch Prevention shield, 3-sample median rest spike killer, constant-lag active EMA (`1/4` Hyper-Tachyon / `1/2` normal) | Zero deadband | Zero deadband |
| Full 61-key readout | 130.4 /s, 7.74 ms p50 | ~802 to 889 /s, ~1.12 to 1.25 ms p50 | N/A | N/A |
| Actuation range | 0.10 to 3.50 mm, app cap | 0.10 to 4.00 mm in 0.01 mm steps | 0.10 to 4.00 mm | 0.10 to 4.00 mm |
| Mixed-switch storage | Stock only, types 10 and 11 broken | Saved onboard with dynamic Hall curves for 3.4, 3.5, and 4.0 mm switches | Onboard | Onboard |
| Rapid Trigger | Standard RT clamped to 0.02 mm | 0.01 mm Continuous Rapid Trigger with split press and release | Continuous RT | Continuous RT |
| Tachyon mode | Cosmetic flag | Dark-room Static RGB stays lit while animations pause, 0 Hz idle RGB SPI traffic, auto-activates Hyper-Tachyon priority keys | Tachyon Mode | Tachyon Mode |
| Onboard profiles | 1 | 4 profiles, P1 to P4 | 4 | 4 |
| Advanced keys and macros | 20 slots total | 32 slots per profile, 128 total, plus 128-node macros | RS, SOCD, DKS, MT, TGL | RS, SOCD, DKS, MT, TGL |
| RGB lighting | 1 global effect | Per-key base, 4 effect layers, Rapid Trigger glow, dynamic GCCR, Caps Lock and Fn indicators | Layered RGB | Layered RGB |
| Analog gamepad | No | XInput sticks, triggers, and custom curves | Yes | Yes |
| Configurator | Cloud web at `hub.f.gg` | Leiifa60 HE and Leiifa60 HE Web with Board Health, built-in updater, and Undo/Redo | Wootility | Wootility |

In the table above, `us` means microseconds, `um` means micrometers, ADC is the analog-to-digital converter that reads magnetic sensor voltages, and EMA is an exponential moving average filter that smooths electrical noise without adding fixed lag.

---

## Quick preview

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/actuation.png" alt="Actuation Point and Live Travel Feedback" />
      <br />
      <strong>Actuation and live travel</strong><br />
      Set per-key actuation and Rapid Trigger with live press-depth meters and mixed 3.4, 3.5, and 4.0 mm switch profiles.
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

---

## Compatibility and safety

> **MAD60 HE V2 only.**
> Do not flash LeiifaMLv2 onto a MAD60 HE V1 or any other keyboard. Both Leiifa60 HE and Leiifa60 HE Web block V1 USB device IDs before flashing can start.

- **Factory recovery stays untouched.** LeiifaMLv2 installs only into the application partition at `0x08010000`. It never erases or modifies the original 32 KB factory recovery bootloader.
- **Offline checks run before every flash.** Both apps verify the firmware checksum, header, size limits, and CRC32 integrity offline before sending data. They also check laptop battery power and block system or browser sleep during an update.
- **Reverting to Stock HE 1.01 requires your own firmware copy.** This repository does not redistribute proprietary MADLIONS firmware files. Before upgrading, both apps prompt you to export `stock-default.json` and keep your manufacturer Stock `.bin` file so you can restore Stock HE 1.01 later.

---

## Getting started

### Leiifa60 HE Web on Windows, Linux, and macOS

1. Close `hub.f.gg` and `leiifa60-he.exe` so only one program accesses the keyboard over USB.
2. On Linux, open [keyboard.leiifa.tech](https://keyboard.leiifa.tech), click the Linux USB help link on the landing screen, and run the single `udev` command for vendor ID `373b`. Unplug and reconnect the keyboard once after running it.
3. Open [keyboard.leiifa.tech](https://keyboard.leiifa.tech) in Chrome, Edge, Brave, or Opera. Firefox and Safari do not support WebHID.
4. Plug in your MAD60 HE V2, click **Connect Keyboard**, pick the keyboard in the browser popup, and click **Connect**.

### Leiifa60 HE on Windows

1. Click the **Download Desktop App** badge at the top of this page, or download `Leiifa60-HE-v2.14-Windows-x64.zip` from the [Latest Release](https://github.com/Leiifa/Leiifa60-HE/releases/latest) page. Ignore GitHub's `Source code` archives.
2. Right-click the `.zip` file, click **Extract All...**, and unpack it to a regular folder such as Documents or Desktop. Because LeiifaMLv2 v2.14 is embedded inside `leiifa60-he.exe`, you can move `leiifa60-he.exe` to any folder and still flash firmware or check for updates.
3. Close `hub.f.gg` and `keyboard.leiifa.tech` so the desktop app has exclusive USB access.
4. Plug in your MAD60 HE V2 with a USB cable.
5. Open the extracted `Leiifa60-HE-v2.14` folder and launch `leiifa60-he.exe`. If Windows shows a blue "Windows protected your PC" prompt, click **More info**, then click **Run anyway**. Windows displays that prompt because this free project does not pay for a code-signing certificate.
6. Confirm your keyboard status under **MAD60 HE V2** in the left sidebar.

### Upgrade from Stock HE 1.01 to LeiifaMLv2 v2.14

Upgrading a MAD60 HE V2 from Stock HE 1.01 takes about 10 seconds inside either app:

1. Open **Setup** in the left sidebar, then click **Firmware**.
2. Click the backup button to save `stock-default.json`. Keep a copy of the official MADLIONS Stock `.bin` if you want the option to revert to Stock HE 1.01 later.
3. Click **Upgrade to LeiifaMLv2 v2.14**. You do not need to download a separate `.bin` file because both Leiifa60 HE Web and `leiifa60-he.exe` bundle and verify LeiifaMLv2 v2.14 offline.
4. Wait about 10 seconds without unplugging the cable.
   - In Leiifa60 HE Web, the keyboard switches USB modes from Stock HE 1.01 to Bootloader and then to LeiifaMLv2 v2.14. Select the keyboard in the browser popup when it enters Bootloader mode and click **Connect**. Repeat that step once more after the board restarts.
   - In Leiifa60 HE, the app reconnects without prompts.
5. Set your actuation point, Rapid Trigger, lighting, or mixed 3.4, 3.5, and 4.0 mm switch types, then click **Save** in the top-right corner. Open **General Settings** and then **Board Health**, or run `madctl health`, to inspect live chip temperature, 3.3 V rail voltage, and scan rate.

### Recovering from an interrupted flash

An interrupted flash does not brick the keyboard because the 32 KB factory recovery bootloader remains untouched. If the USB cable disconnects mid-update, the MAD60 HE V2 stays in recovery mode under USB ID `373B:210D`. Reconnect in either app and flash LeiifaMLv2 v2.14 again.

---

## Documentation

The `docs/` folder contains plain-language guides for MAD60 HE V2 settings and USB protocol details:

- [Performance and calibration](docs/performance.md) explains actuation points, Rapid Trigger, deadzones, calibration, and switch curves.
- [Lighting](docs/lighting.md) explains the LeiifaMLv2 layered RGB engine, Caps Lock and Fn indicators, and Stock HE 1.01 backlight effects.
- [Keymap and macros](docs/keymap-and-macros.md) explains layers, remapping, matrix positions, and macro storage.
- [Advanced keys and other settings](docs/advanced-keys-and-other.md) explains DKS, MT, TGL, RS, SOCD, and onboard switches.

---

## Build from source

### Desktop app and CLI in Rust on Windows x64

Building requires Rust edition 2024. Release builds of the GPUI desktop app require `fxc.exe` via `GPUI_FXC_PATH` to compile DirectX shaders. Debug builds compile without `fxc.exe`.

The `madctl` command-line tool also includes `madctl overlay`, which starts a local OBS browser-source key overlay and browser configuration page on Windows for displaying live key presses and travel.

```powershell
# Run the desktop app in debug mode
cargo run --features leiifa --bin leiifa60-he

# Build the release desktop app and madctl CLI
cargo build --release --features leiifa --bin leiifa60-he --bin madctl

# Run all 95 Rust tests
cargo test --features leiifa
```

### Leiifa60 HE Web with React 19, TypeScript, Vite, and Tailwind v4

```powershell
cd web
npm install
npm run dev      # local dev server
npm test         # 79 unit tests
npm run build    # production bundle in web/dist/
```

### LeiifaMLv2 firmware with PlatformIO

```powershell
cd firmware/libhmk
python setup.py -k mad60he-v2   # generates gitignored platformio.ini
pio run -e mad60he-v2
```

The repository includes a pre-verified LeiifaMLv2 v2.14 IAP image at `firmware/builds/mad60he-v2-stage4-rgb-iap.bin`. Both `leiifa60-he.exe` and `web/public/firmware/` bundle this binary.

---

## Repository layout

```text
├── src/                  # Rust core library, madctl CLI with OBS overlay, and GPUI desktop app
├── web/                  # Leiifa60 HE Web configurator hosted at keyboard.leiifa.tech
├── firmware/
│   ├── libhmk/           # LeiifaMLv2 AT32F405 Hall-effect and layered RGB firmware
│   └── builds/           # Pre-verified LeiifaMLv2 v2.14 IAP firmware binary
├── docs/                 # User guides, roadmap, and screenshots
├── research/             # Hardware notes, pinouts, and benchmark logs
└── tools/                # Offline firmware verifier and calibration scripts
```

---

## Support and credits

Support development on [Ko-fi](https://ko-fi.com/leiifa).

Credits and license details:

- LeiifaMLv2 builds on [peppapighs/libhmk](https://github.com/peppapighs/libhmk) under GPL-3.0. See [`firmware/libhmk/LICENSE`](firmware/libhmk/LICENSE).
- UI icons use Google Material Symbols under Apache-2.0. See [`assets/icons/LICENSE-material-symbols.txt`](assets/icons/LICENSE-material-symbols.txt).
- Leiifa60 HE is an independent community project with no affiliation with MADLIONS, FGG, ATK, or Wooting. Flashing third-party firmware carries hardware risk, so keep a settings backup before updating.
