# Leiifa60 HE

**An offline, native Rust desktop configurator, CLI, and open-source 8.2 kHz Hall-effect firmware suite for the MADLIONS MAD60 HE V2.**

No browser tabs. No cloud accounts. No telemetry. Built with Rust + [GPUI](https://www.gpui.rs/) on Windows and [libhmk](https://github.com/peppapighs/libhmk) on Artery `AT32F405RCT7`.

<p align="center">
  <img src="docs/screenshots/quick.png" alt="Leiifa60 HE — Quick Settings" width="100%" />
</p>

---

## Why Leiifa60 HE?

The MAD60 HE V2 ships with capable hardware — an **Artery `AT32F405RCT7`** (Cortex-M4F with native USB 2.0 High-Speed PHY), **Awinic `AW20216S`** SPI RGB driver, and **61 linear Hall-effect sensors** — held back by a cloud web driver and a conservative stock firmware (`HE 1.01`).

**Leiifa60 HE** fixes both halves of the stack:

1. **A flagship native desktop driver (`leiifa60-he`) + CLI (`madctl`)** that talks directly over USB HID, works 100% offline, supports both **Stock HE 1.01** and **Custom `libhmk`** seamlessly, and verifies every write with read-before-write + read-back diffs.
2. **A custom open-source firmware (`firmware/libhmk`)** engineered specifically for the `61TR_8K_REV2.0` PCB that doubles the true Hall-effect scan rate, eliminates deadband & filter lag, unlocks 4 onboard profiles, Continuous Rapid Trigger, Layered RGB + Live RT Glow + v2.09 Caps Lock & Fn Layer Indicators, Real Tachyon Mode, and Analog XInput Gamepad — while keeping the factory 32 KB recovery bootloader completely untouched.

---

## Stock HE 1.01 vs. Custom `libhmk` v2.08 vs. Wooting 60HE (v1 & v2)

Every MAD60 HE V2 number below was measured directly on real hardware (`research/benchmarks/stock-he-1.01-baseline-2026-12-01.json`, `custom-libhmk-benchmark-2026-12-01.json`, and `custom-libhmk-v2.08-benchmark-2026-12-02.json`). Wooting 60HE+ (v1) and 60HE v2 columns reflect official published specifications for flagship comparison.

<p align="center">
  <img src="docs/screenshots/benchmark-comparison.svg" alt="MAD60 HE V2 Stock vs Custom libhmk v2.08 vs Wooting 60HE v1 and v2 Benchmark Comparison" width="100%" />
</p>

| Metric / Capability | MAD60 HE V2 — Stock (`HE 1.01`) | MAD60 HE V2 — Custom `libhmk` (`v2.08`) | Wooting 60HE+ (`v1`) *(Spec)* | Wooting 60HE `v2` *(Spec)* |
| --- | --- | --- | --- | --- |
| **True Hall-Effect Scan Rate** | `4,000 Hz` | **`~8,237 Hz`** (**2.06×** stock) | `1,000 Hz` *(1K Tachyon)* | `8,000 Hz` *(True 8K)* |
| **USB Polling Rate** | `8,000 Hz` *(2:1 oversampled)* | **`8,000 Hz`** *(1:1 native USB HS)* | `1,000 Hz` | `8,000 Hz` |
| **MCU Core Clock** | `196 MHz` (`AT32F405RCT7`) | **`216 MHz`** (`AT32F405RCT7`) | ARM Cortex-M | High-speed 8K MCU |
| **USB RTT Jitter (SD)** | `190.62 µs` *(measured)* | **`10.88–18.77 µs`** (**10×–17.5× steadier**) | — | — |
| **Worst-Case USB Spike** | `4,215.3 µs` *(measured)* | **`469.6–721.0 µs`** (**5.8×–9.0× lower**) | — | — |
| **61-Key Telemetry Throughput** | `130.4 sweeps/s` *(measured)* | **`889.3 sweeps/s`** (**6.8× faster**) | — | — |
| **Sensor Filtering & Deadband** | `9-tap` (`1.00 ms` delay) + `±5/±8` ADC deadband | **Zero deadband**, EMA `α=1/4`, **`1.47 µm`** rest noise (`0/61` drift keys) | Zero deadband | Zero deadband |
| **Tachyon / Competitive Mode** | Cosmetic `0x1E` flag + hidden `< 3 mm` `0.02 mm` RT floor | **Real Tachyon Mode** (halts `SPI3` RGB, zero scan jitter, event-driven v2.09 indicators) | **Tachyon Mode** | **Tachyon Mode** |
| **Rapid Trigger** | Standard RT + split press/release | **Continuous Rapid Trigger** + split press/release | **Continuous RT** | **Continuous RT** |
| **Onboard Profiles** | `1` profile | **`4` onboard profiles (`P1–P4`)** | `4` profiles | `4` profiles |
| **RGB Engine** | Single global effect (1 of 21) | **Base + 4 stackable Effect Layers + Live RT Glow + v2.09 Caps/Fn Smart Indicators** | Layered RGB + RT | Layered RGB + RT |
| **Advanced Keys** | `20` slots total | **`32` slots / profile** (`128` total: RS, SOCD, DKS, MT, TGL) | Rappy Snappy, SOCD, DKS, MT, TGL | Rappy Snappy, SOCD, DKS, MT, TGL |
| **Analog Gamepad** | Not available | **Native XInput analog joystick & triggers** | **XInput / DInput** | **XInput / DInput** |
| **Firmware & Driver Model** | Closed binary · Cloud web driver | **Open-source firmware · Offline native Rust app** | Proprietary · Wootility | Proprietary · Wootility |
| **Recovery & Safety** | IAP/DFU wipes EEPROM; switch types `10`/`11` NULL-vtable bug | **Page-0 `MD60` CRC32 self-check**, WDT/HardFault auto-bootloader, 32 KB factory recovery untouched | Dual-bank / recovery | Dual-bank / recovery |

---

## Desktop Studio Tour

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/actuation.png" alt="Actuation Point and Live Travel Feedback" />
      <br />
      <strong>Actuation Point &amp; Live Travel</strong> — Per-key calibrated switch travel curves (mixed 3.4 / 3.5 / 4.0 mm switches), calibrated range ticks, inline-unit monospace wells, and live Hall-effect press depth bars.
    </td>
    <td width="50%">
      <img src="docs/screenshots/lighting.png" alt="Layered Lighting Studio" />
      <br />
      <strong>Layered Lighting Studio</strong> — Base Layer (Off / Solid / Gradient / 24-bit Per-Key Paint), 4 stackable Effect Layers including Live RT Depth Glow, v2.09 Caps Lock &amp; Fn Layer Indicators (Single Layer Color or Automatic Smart Groups + Active Profile Highlight, Tachyon-safe event-driven updates), 8 built-in presets, and a 70% rail-stability cap with optional 100% unlock.
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/general.png" alt="General Settings and Firmware Switcher" />
      <br />
      <strong>General Settings &amp; Firmware Switcher</strong> — Structured hardware telemetry, 8 WCAG AA accent presets, White/Black board finish, onboard profile names/icons, 1 kHz / 8 kHz polling, and safe 3-way USB-C firmware switching.
    </td>
    <td width="50%">
      <img src="docs/screenshots/help.png" alt="Built-in Quick Guides and Offline Docs" />
      <br />
      <strong>Offline-First Help &amp; Quick Guides</strong> — Contextual hover/pin <code>?</code> popovers on every setting, interactive local markdown documentation, and built-in hardware guides.
    </td>
  </tr>
</table>

### Key UX & Safety Highlights

- **Draft-first with Read-Back Verification**: Nothing touches your keyboard until you press **Save** / **Apply changes**. Edits support full `Ctrl+Z` / `Ctrl+Y` Undo/Redo, per-key dirty dots, sidebar dirty badges, a plain-English change diff modal, read-before-write conflict detection, and post-write read-back diffs.
- **Safe 3-Way Firmware Switcher**: Verifies firmware images offline (header, vector table, size bounds, Page-0 CRC32), checks AC power, pauses Windows sleep during flashing, backs up settings automatically, and never touches the 32 KB factory recovery bootloader (`0x08000000..0x08007FFF`).
- **Single-Instance & Zero Bloat**: Enforces a single running Windows instance (re-launching restores and focuses the existing window cleanly without fighting over the Raw HID interface).
- **Keyboard-First Accessibility**: Full `Tab` / `Shift+Tab` focus cycling with visible focus rings, spatial arrow-key + `Space` selection on the 61-key matrix, `Alt+1..6` page shortcuts, `[`/`]` value stepping, and `Ctrl+V` paste in every inline editor.
- **Mixed-Switch Ready**: Assign different magnetic switch travel profiles per key (e.g., 3.5 mm factory, 3.4 mm Geonworks Raptor HE V2, 4.0 mm Magnetic Amber / Jade) with guided sensor calibration and swing anomaly detection.

---

## Quick Start

### Prerequisites

- **Hardware**: **MADLIONS MAD60 HE V2** (`AT32F405RCT7`, PCB `61TR_8K_REV2.0`, Stock USB `373B:1122` / Custom `373B:1123`).
  > **Warning:** Do **not** flash MAD60 HE V2 firmware onto a MAD60 HE **V1** or any other board.
- **OS**: Windows 10/11 (x64)
- **Toolchain**: Rust (`edition 2024`)
  - Release builds of `leiifa60-he` require `fxc.exe` (via `GPUI_FXC_PATH`, e.g. from the `Microsoft.Windows.SDK.CPP` NuGet package) for GPUI DirectX shader compilation. Debug builds work out of the box.

### Build & Run

```powershell
# Run the native desktop GUI (debug)
cargo run --features leiifa --bin leiifa60-he

# Build optimized release GUI binary
cargo build --release --features leiifa --bin leiifa60-he

# Build the headless CLI (fast, no GPUI dependency)
cargo build --release --bin madctl

# Run the full unit test suite (79 protocol, draft, IAP & libhmk tests)
cargo test --lib
```

Useful CLI examples:

```powershell
# Inspect connected keyboard & capabilities
cargo run --bin madctl -- info

# Take a full offline JSON backup
cargo run --bin madctl -- backup save my-backup.json

# Launch the GUI directly to a specific page or look
cargo run --features leiifa --bin leiifa60-he -- --page lighting --look black
```

### Building Custom `libhmk` Firmware

The custom AT32F405 firmware source lives in [`firmware/libhmk`](firmware/libhmk) (PlatformIO project). A pre-verified custom **v2.09** IAP image (with Caps Lock & Fn Layer RGB Indicators) is included at `firmware/builds/mad60he-v2-stage4-rgb-iap.bin` (and archived at `firmware/builds/mad60he-v2-stage4-rgb-v2.09-iap.bin`).

```powershell
cd firmware/libhmk
pio run -e mad60he-v2
```

> **Returning to Stock HE 1.01 (Bring Your Own Stock `.bin`):** Proprietary MADLIONS stock firmware is **not** redistributed in this repository. Before switching to Custom `libhmk`, Leiifa60 HE automatically saves your keyboard's **default Stock configuration** to `%APPDATA%\Leiifa60-HE\backups\stock-default.json` (or click **Save Default Config** anytime on Stock). To switch back to Stock later, click **Import Stock .bin…** in **General Settings → Firmware** to verify and store your own official MAD60 HE V2 stock `.bin` inside `%APPDATA%\Leiifa60-HE\firmware\stock.bin`, then click **Switch to Stock** — your saved default configuration will be restored automatically. *(Note: the stock AT32F405 DuckBread IAP bootloader is write-only over USB HID and cannot dump raw flash without an SWD debugger.)*

---

## Repository Structure

```text
├── src/
│   ├── bin/leiifa60-he/    # Native GPUI desktop studio (theme, widgets, keyboard, Stock & Custom UI)
│   ├── features/           # Stock HE 1.01 protocol modules (performance, lighting, keymap, advanced)
│   ├── draft.rs            # Draft staging, undo/redo, read-modify-write & read-back diff engine
│   ├── iap.rs              # DuckBread IAP (373B:210D) offline verifier & safe USB-C flasher
│   ├── libhmk.rs           # Custom libhmk (373B:1123) HID protocol client & backup codec
│   ├── proto.rs            # Low-level HID framing & destructive-command safety blocklist
│   └── worker.rs           # Non-blocking background USB HID thread
├── firmware/
│   ├── libhmk/             # Custom AT32F405 8.2 kHz Hall-effect + AW20216S Layered RGB firmware
│   └── builds/             # Verified custom IAP firmware image
├── docs/                   # Plain-English hardware guides, protocol docs, roadmap & screenshots
├── research/               # Hardware reverse-engineering notes, pinouts & benchmark datasets
├── examples/               # Hardware benchmark & bring-up utilities
└── tools/                  # LUT fitting & offline firmware verification scripts
```

---

## Credits & Disclaimer

- Custom firmware builds on [**peppapighs/libhmk**](https://github.com/peppapighs/libhmk) (GPL-3.0, see [`firmware/libhmk/LICENSE`](firmware/libhmk/LICENSE)).
- UI icons include Google **Material Symbols** (Apache-2.0, see [`assets/icons/LICENSE-material-symbols.txt`](assets/icons/LICENSE-material-symbols.txt)).
- Switch cutaway visuals are for reference only; Leiifa60 HE is an independent community project and is not affiliated with or endorsed by MADLIONS / FGG / ATK or Wooting.
- Flashing custom firmware carries inherent hardware risk. While Leiifa60 HE includes multiple offline verification, power/sleep, and bootloader-protection safeguards, use at your own risk and always save a backup first.
