# Leiifa60 HE

An open-source firmware (**LeiifaMLv2**) and configurator for the **MADLIONS MAD60 HE V2** Hall-effect keyboard.

Use it straight in your browser with no install, or download the offline Windows app. No account required, no background bloat, and no tracking.

<p align="center">
  <a href="https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/Leiifa60-HE-v2.12-Windows-x64.zip">
    <img src="https://img.shields.io/badge/Download%20Desktop%20App-Windows%20(.zip)-F3D660?style=for-the-badge&logo=windows&logoColor=1A1A1A" alt="Download Desktop App for Windows (ZIP)" />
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

- **Web App ([leiifa.pages.dev](https://leiifa.pages.dev))** *(Windows, Linux, and macOS)*: Open it in Chrome, Edge, Brave, or Opera and plug in your keyboard. Nothing to install, full feature parity with the desktop app, and you can try Demo Mode even without plugging the board in.
- **Windows Desktop App ([Download `Leiifa60-HE-v2.12-Windows-x64.zip`](https://github.com/Leiifa/Leiifa60-HE/releases/latest/download/Leiifa60-HE-v2.12-Windows-x64.zip))** *(Windows 10/11 64-bit)*: A portable `.zip` bundle that runs 100% offline with the desktop app (which embeds the verified `LeiifaMLv2 v2.12` firmware directly inside `leiifa60-he.exe`), built-in help guides, and an optional on-demand GitHub update checker. No installer, no account, and no browser tabs needed.

*(Using Linux or macOS? The native desktop app is Windows-only right now, so use the **[Web App](https://leiifa.pages.dev)** in any Chromium browser instead.)*

Both the desktop app and the web app work with the **LeiifaMLv2 v2.12** firmware and stay in sync automatically because your profiles, lighting, and switch types live right on the keyboard.

---

## Why replace the factory firmware?

Your $50 keyboard is sitting on a genuinely great chipset (a fast 196 MHz Cortex-M4F with native High-Speed USB), and the factory `HE 1.01` firmware is completely wasting it. After testing and inspecting the stock firmware directly on the board, here is what it is actually doing out of the box:

- **Half-speed scanning dressed up as 8 kHz**: It sends USB reports at 8,000 Hz, but the board only scans your switches at **4,000 Hz** (so half the USB polls just repeat stale data) and puts a **1 ms filter and deadband** on top of every key.
- **Noisy, inconsistent USB timing**: Measured USB jitter on stock firmware sits at **190.6 us**, over 10x rougher than what this chip is actually capable of.
- **"Competitive Mode" is a placebo**: Turning Competitive Mode on in the official driver does not change how the keyboard scans or triggers keys at all. It only flips a flag so the website unlocks `0.01 mm` sliders, while the firmware quietly clamps Rapid Trigger back up to `0.02 mm` across most of the keystroke anyway.
- **Locked down and buggy switch support**: The official web app locks the whole keyboard to `3.5 mm` switches even if you swap in `3.4 mm` or `4.0 mm` switches, and two of the stock firmware's own switch slots (types 10 and 11) were left uninitialized and turn any key assigned to them completely dead (`0 mm`).
- **Barebones features and no updates**: You only get 1 onboard profile, basic Rapid Trigger (no Continuous Rapid Trigger), basic single-effect lighting, no analog gamepad mode, and MADLIONS never released a single update past `HE 1.01`.

---

## Stock Firmware vs. LeiifaMLv2 (v2.12)

All MAD60 HE V2 numbers below were measured directly on hardware (`research/benchmarks/*.json`). Wooting 60HE specs are included for reference.

<p align="center">
  <img src="docs/screenshots/benchmark-comparison.svg" alt="MAD60 HE V2 Hardware Benchmarks: Stock HE 1.01 vs LeiifaMLv2" width="100%" />
</p>

| Capability | Stock (`HE 1.01`) | LeiifaMLv2 (`v2.12`) | Wooting 60HE+ (`v1`) | Wooting 60HE (`v2`) |
| :--- | :--- | :--- | :--- | :--- |
| **Hall Scan Pipeline** | `4,000 Hz` (ADC overclocked) | **`~4,044 Hz` tear-free** (`28 MHz` true in-spec ADC, `0/61` ghosts, hardware `TMR3` trigger) | `1,000 Hz` | `8,000 Hz` |
| **USB Polling Rate** | `8,000 Hz` (2:1 repeat) | **`8,000 Hz`** native HS (`0` timer IRQs, `0 ns` active-burst wake-up delay) | `1,000 Hz` | `8,000 Hz` |
| **USB Jitter / Max Spike** | `190.6 us` / `4,215 us` | **`10.9-18.8 us`** / **`470-539 us`** | N/A | N/A |
| **Thermal & Power** | 100% busy loop, RGB always on | **`1.2V` `168 MHz` + `__WFI()` sleep** (`10 ms` grace, `2 ms` PC-sleep wake), idle-zero RGB, hardware LED shutdown, live die temp `°C` | Standard | Standard |
| **Filter Delay / Rest Noise** | `1,000 us` + deadband | **Adaptive EMA**, zero ghosting, `1.31 um` rest noise (`0.46 cnt` mean SD) | Zero deadband | Zero deadband |
| **Full 61-Key Readout** | `130.4 /s` (`7.74 ms` p50) | **`889.3 /s`** (`1.12 ms` p50) | N/A | N/A |
| **Actuation Range** | `0.10-3.50 mm` (app cap) | **`0.10-4.00 mm`** (`0.01 mm` steps) | `0.10-4.00 mm` | `0.10-4.00 mm` |
| **Mixed-Switch Storage** | Stock only (types 10/11 broken) | **Saved onboard + dynamic Hall curves** (3.4 / 3.5 / 4.0 mm) | Onboard | Onboard |
| **Rapid Trigger** | Standard RT (clamped to `0.02 mm`) | **`0.01 mm` Continuous RT** (split press/release) | Continuous RT | Continuous RT |
| **Tachyon Mode** | Cosmetic flag | **Real Tachyon** (`0 Hz` idle RGB SPI, `0` timer IRQs) | Tachyon Mode | Tachyon Mode |
| **Onboard Profiles** | 1 | **4 (`P1-P4`)** | 4 | 4 |
| **Advanced Keys & Macros** | 20 slots total | **32 slots/profile** (128 total) + 128-node macros | RS, SOCD, DKS, MT, TGL | RS, SOCD, DKS, MT, TGL |
| **RGB Lighting** | 1 global effect | **Per-key base + 4 layers + RT glow + dynamic GCCR + indicators** | Layered RGB | Layered RGB |
| **Analog Gamepad** | No | **XInput** (sticks, triggers, custom curves) | Yes | Yes |
| **Configurator** | Cloud web (`hub.f.gg`) | **Offline Desktop & Web App** (live Board Health, built-in updater, Undo/Redo) | Wootility | Wootility |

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

- **Factory recovery stays untouched**: **LeiifaMLv2** only installs into the app partition (`0x08010000`). The keyboard's original 32 KB factory recovery bootloader is never erased or overwritten.
- **Built-in safety checks before every flash**: Every firmware file is checked offline (checksum, header, size limits, and integrity CRC32) before flashing starts. The app also checks laptop battery/power and prevents Windows or your browser from going to sleep mid-update.
- **Want to go back to Stock later?** Proprietary MADLIONS stock firmware is not redistributed in this repo. Before upgrading from Stock, both the web and desktop apps guide you to back up your Stock settings (`stock-default.json`) and save the official Stock `.bin` from the manufacturer so you can revert and restore your original settings anytime.

---

## Step-by-Step Getting Started Guide

New to this? Follow the steps below for whichever version you want to use.

### Option 1: Web App (Windows, Linux, and macOS)

1. **Close other keyboard apps** (such as `hub.f.gg` or `leiifa60-he.exe`) so only one app talks to your keyboard at a time.
2. **Linux users only (one-time USB permission setup)**: Open [https://leiifa.pages.dev](https://leiifa.pages.dev), click the Linux USB help link on the landing screen, and run the one-line `udev` command it shows so your browser can access vendor ID `373b`. Unplug and replug your keyboard once after running it.
3. **Open the Web App**: Go to **[https://leiifa.pages.dev](https://leiifa.pages.dev)** in a Chromium browser (**Chrome**, **Edge**, **Brave**, or **Opera**). *(Firefox and Safari do not support WebHID.)*
4. **Connect your keyboard**: Plug in your MAD60 HE V2, click **Connect Keyboard**, pick your keyboard from the browser popup, and click **Connect**.

### Option 2: Windows Desktop App (100% Offline)

1. **Download the ZIP**: Click the yellow **Download Desktop App** button at the top of this page (or grab **`Leiifa60-HE-v2.12-Windows-x64.zip`** from the **[Latest Release](https://github.com/Leiifa/Leiifa60-HE/releases/latest)**; you can ignore GitHub's `Source code` files).
2. **Extract the ZIP**: Right-click the downloaded `.zip` file, click **Extract All...**, and extract it to a normal folder (like your Desktop or Documents).
   *Tip: `LeiifaMLv2 v2.12` is embedded directly inside `leiifa60-he.exe`, so you can even move `leiifa60-he.exe` anywhere on your PC and it will still be able to flash and check for updates.*
3. **Close browser tabs using the keyboard**: Close `hub.f.gg` or `leiifa.pages.dev` so the desktop app has clean USB access.
4. **Plug in your MAD60 HE V2** with a USB cable.
5. **Launch the app**: Open the extracted `Leiifa60-HE-v2.12` folder and double-click **`leiifa60-he.exe`**.
   - If Windows shows a blue **"Windows protected your PC"** popup, click **More info**, then click **Run anyway**. This happens only because the app is free and indie-built without a paid signing certificate.
6. **Check your connection**: Your keyboard status will appear under **MAD60 HE V2** in the left sidebar.

### Upgrading from Stock (`HE 1.01`) to LeiifaMLv2 (`v2.12`)

If your keyboard is still on the factory MADLIONS firmware (`HE 1.01`), you can upgrade in about 10 seconds inside either app:

1. Open **Setup** in the left sidebar, then click **Firmware**.
2. **Save a backup of your Stock settings**: Click the backup button to save `stock-default.json`.
   *(If you think you might ever want to revert to factory Stock firmware later, also keep a copy of the official MADLIONS/ATK Stock `.bin`.)*
3. **Click Upgrade to LeiifaMLv2 v2.12**: You do not need to download a separate `.bin` file. Both the Web App and `leiifa60-he.exe` already include the verified `LeiifaMLv2 v2.12` firmware and check it automatically before flashing.
4. **Wait about 10 seconds without unplugging**:
   - **On the Web App**: Your keyboard briefly switches USB modes (`Stock` -> `Bootloader` -> `LeiifaMLv2 v2.12`), so Chrome will ask you to pick the keyboard in the popup when it enters Bootloader mode and once more after it restarts. Just pick it and click **Connect** each time.
   - **On the Windows Desktop App**: It reconnects on its own.
5. **Customize and Save**: Set your actuation point, Rapid Trigger, lighting, or mixed switch types (3.4 mm / 3.5 mm / 4.0 mm), then click **Save** in the top-right corner to write your changes to the keyboard. You can also check **General Settings -> Board Health** (or run `madctl health`) to see live chip temperature, 3.3 V rail voltage, and live scan rate.

**What if I unplug the cable by accident mid-flash?**
Your keyboard is still safe. The original 32 KB factory recovery bootloader is never touched. If an update gets interrupted, the board simply stays in recovery mode (`373B:210D`) where you can reconnect in either app and flash `LeiifaMLv2 v2.12` again.

---

## Building from Source (For Developers)

### Desktop App & CLI (Rust, Windows x64)
Requires Rust (edition 2024). Release builds of the GPUI app need `fxc.exe` (`GPUI_FXC_PATH`) for DirectX shaders; debug builds work out of the box.

```powershell
# Run the desktop app in debug mode
cargo run --features leiifa --bin leiifa60-he

# Build release desktop app and CLI
cargo build --release --features leiifa --bin leiifa60-he --bin madctl

# Run all 84 Rust tests
cargo test --all-targets --features leiifa
```

### Web App (React 19 + TypeScript + Vite + Tailwind v4)

```powershell
cd web
npm install
npm run dev      # local dev server
npm test         # 72 unit tests
npm run build    # production bundle in web/dist/
```

### LeiifaMLv2 Firmware (`firmware/libhmk`, PlatformIO)

```powershell
cd firmware/libhmk
python setup.py -k mad60he-v2   # generates platformio.ini (gitignored)
pio run -e mad60he-v2
```

A pre-verified **LeiifaMLv2 v2.12** IAP image is already included at `firmware/builds/mad60he-v2-stage4-rgb-iap.bin`, embedded inside `leiifa60-he.exe`, and bundled into `web/public/firmware/`.

---

## Repo Layout

```text
├── src/                  # Rust core library, madctl CLI, and native GPUI desktop app
├── web/                  # Browser WebHID studio hosted at leiifa.pages.dev
├── firmware/
│   ├── libhmk/           # LeiifaMLv2 AT32F405 Hall-effect & layered RGB firmware
│   └── builds/           # Pre-verified LeiifaMLv2 v2.12 IAP firmware binary
├── docs/                 # Plain-English guides, roadmap, and screenshots
├── research/             # Hardware notes, pinouts, and benchmark results
└── tools/                # Offline firmware verifier and calibration scripts
```

---

## Support & Credits

If this project made your MAD60 HE V2 feel better to use and you want to support my work:

- **Ko-fi**: [https://ko-fi.com/leiifa](https://ko-fi.com/leiifa)

Credits and disclaimer:
- LeiifaMLv2 builds on [**peppapighs/libhmk**](https://github.com/peppapighs/libhmk) (GPL-3.0, see [`firmware/libhmk/LICENSE`](firmware/libhmk/LICENSE)).
- UI icons include Google **Material Symbols** (Apache-2.0, see [`assets/icons/LICENSE-material-symbols.txt`](assets/icons/LICENSE-material-symbols.txt)).
- Leiifa60 HE is an independent community project and is not affiliated with MADLIONS, FGG, ATK, or Wooting. Flashing third-party firmware always carries some hardware risk, so please keep a backup and use at your own discretion.
