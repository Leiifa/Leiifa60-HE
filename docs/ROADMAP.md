# madctl roadmap

Goal: an offline replacement for the MADLIONS web driver (hub.f.gg) for the
MAD60 HE V2, as one Windows .exe with a real window, plus the existing CLI.

## Phase 0: Protocol and CLI (done)

- [x] Find the keyboard's config interface (USB 373B:1122, usage page FF60)
- [x] Decode the web driver's protocol (obfuscated JS, sandboxed string decoding)
- [x] Rust modules for every tab: keymap, macros, lighting, performance, advanced keys, other settings
- [x] Plain-English docs for every setting (`docs/*.md`)
- [x] Firmware map of HE 1.01, read-only (`docs/firmware-map.md`)
- [x] Capability gate: writes allowed only on verified firmware
- [x] Dangerous commands blocked (factory reset, bootloader, firmware update, EEPROM/keymap wipe)
- [x] Full read-only backup (`backups/full-2026-11-30.json`)

## Phase 1: GUI foundation (done)

- [x] Split into a library crate shared by the CLI and the GUI
- [x] `madctl-gui.exe`: native window (egui), no console window
- [x] Background keyboard thread so the window never freezes during USB I/O
- [x] Connect / reconnect, with device and firmware shown in the top bar
- [x] Writes blocked in the UI when the firmware isn't verified
- [x] Clickable keyboard widget (real 61-key layout, multi-select)
- [x] Shared look: tabs like the web app, tooltips with the plain-English explanations

## Phase 2: GUI tabs (done, not yet tested on the keyboard)

All tabs build without warnings. Each write checks the firmware gate, then reads
back and shows what the keyboard stored. None of it has run against the real
keyboard yet: that is Phase 3.

- [x] **Performance**: actuation, rapid trigger, deadzone, competitive mode, false-touch prevention, switch type per key
- [x] **Calibration**: guided wizard plus a live key-depth view
- [x] **Lighting**: effect picker, brightness, speed, colour, per-key painting
- [x] **Keymap**: 4 layers, click a key and pick a binding from the full keycode list
- [x] **Macros**: M1-M16 step editor (press/release/delay)
- [x] **Advanced keys**: DKS, hold/tap, toggle, Rappy Snappy, SOCD, 20-key limit shown
- [x] **Other settings**: WASD swap, Mac mode, Win lock, NKRO
- [x] **Backup / restore / firmware**: save and load JSON, show the capability table

## Phase 3: Verify writes on the real keyboard (needs your OK)

- [ ] One small round trip per area: change, read back, unplug, read again, restore
  - [x] Lighting colour (2026-12-01, GUI): `#002720` → `#270426`; keyboard read-back matches, the web driver shows it too, and it survived unplugging (no save command needed).
  - [x] Performance (2026-12-01, CLI + `examples/bulk_perf_test.rs`): single-key actuation and rapid trigger on K, deadzone 0.12/0.16, then the bulk 70-position writes on Esc, K and Fn (first, middle and last packet). Full settings diff showed only the intended changes, the empty slot (2,12) kept its values, everything survived unplugging, and the bulk restore matched the backup exactly.
  - [ ] Still to do: keymap, macros, advanced keys (DKS, hold/tap, toggle, Rappy Snappy/SOCD), feature switches, competitive mode / false-touch prevention
- [ ] Check which settings survive unplugging (lighting has no save command in the web app)
- [ ] Check what the firmware does with out-of-range values
- [ ] Mark each area "write-verified" in the firmware table

## Phase 4: 4 mm switches

- [x] Set switch type 5 (4.0 mm) on the keys with 4 mm switches (B, C first; then Z, X, V; needs a config session, 2026-12-01)
- [x] Geonworks Raptor HE V2 (3.4 mm) on L and ' set to type 3; reads 3.40 mm, mid-travel checked by feel (1.70 mm fires at about half press)
- [x] Recalibrate with the wizard and confirm the full depth reads ~4.0 mm (GUI shows 4 mm on B and C)
- [x] Confirm type 5 survives unplugging (and full press reads 3.99 mm on B and C)
- [x] **Switch setup screen** in the GUI: click the keys you fitted with other switches (or pick a switch model), set their type in one session, go straight to calibration. Show sensor swing as a "check this key" hint only (it overlaps between switch models). Built as Leiifa60 HE's Switch Selector (milestone 3, 2026-12-01); switch-type Apply and whole-keyboard calibration both verified on the keyboard
- [x] Allow actuation and rapid trigger up to each key's own switch-type travel (CLI and GUI check the type per key)

## Phase 5: Polish

- [ ] **GUI overhaul** (plan: `docs/GUI-OVERHAUL.md`): new window **Leiifa60 HE** (`leiifa60-he.exe`, GPUI) in the style of the reference (dark, yellow highlight, icon rail, big clickable keyboard, setting cards, undo/redo, Apply/Revert). The egui window stays until milestone 7
  - [x] Toolkit decided: GPUI (2026-12-01)
  - [x] Milestone 1: rail, sidebars, top bar, toasts, connection and firmware gate with "allow writes anyway", code-drawn keyboard (white default, black selectable) with selection and values; keyboard thread moved into the library (`madctl::worker`, both windows use it); layout widths corrected to standard 60 % (2026-12-01)
  - [x] Milestone 2 built: Quick Settings, Actuation Point (deadzone, false-touch prevention, live depth with the moving switch picture), Rapid Trigger; change list, undo/redo, Apply/Revert (`madctl::draft`, 16 unit tests). Tested read-only on the keyboard (2026-12-01)
  - [x] Milestone 2: first real Apply on the keyboard: K actuation, K rapid trigger and deadzone written from `leiifa60-he.exe`, verified by full backup diff (only intended fields changed, empty slots and `(2,12)` untouched) (owner, 2026-12-01)
  - [x] Milestone 3 built: Switch Selector (switch travel on every key, pick by model or by type 3-11, switch types as drafts written in one config session with read-back), "Calibrate selected keys" (the CLI's calibration steps), "check this key" swing hint. 24 draft tests + 5 new library tests. Tested read-only on the keyboard (2026-12-01)
  - [x] "?" help popovers on every "?" (hover, click to pin, flips at the window edges) and quick menu motion (sidebar width, sliding highlight, hover fades, page fade, overlay slide, toasts and dialogs); keyboard, sliders and drag stay instant (2026-12-01)
  - [x] Milestone 3: first real switch-type write from the new window: Z set to type 4 and back to type 5, read back with the CLI (owner, 2026-12-01)
  - [x] Milestone 3: first calibration from the new window: Calibrate all keys finished with "Calibration saved" and 61/61 keys calibrated; partial-key calibration remains NOT YET VERIFIED (owner, 2026-12-01)
  - [x] Milestone 4 built: Lighting page (all 21 effects with plain names, brightness with >= 60 % stability warning, speed, HSV colour picker + hex input + swatches, per-key colours with live keyboard preview and yellow dots, integrated into `madctl::draft` undo/redo/Apply with 29 draft tests / 45 library tests; backlight effect verified, per-key colours marked NOT YET VERIFIED). Tested read-only on the real keyboard (2026-12-01; awaiting OK before first Lighting Apply)
  - [x] Milestone 5 built: Remap & Macros page (`LAYERS ?` rail with all 4 real layers, `Remap keys` + `Macros` tabs, 4 real 61-key presets Default/Dvorak/Colemak/Workman, `M1`–`M16` step editor with `N / 3091 bytes` memory usage, real searchable collapsible 6-section key picker showing only real MAD60 HE V2 keycodes, integrated into `madctl::draft` with `NOT YET VERIFIED` badges). Tested read-only on the real keyboard (2026-12-01)
  - [x] Milestone 6 built: Advanced Keys page (`LAYERS ?` rail, all 5 real types Rappy Snappy, SOCD, DKS, Mod Tap, Toggle Key with clean in-card editors + `Active Advanced Keys N / 20` limit, DKS/TapDance-before-Keymap write order) & General Settings **Keyboard switches** (NKRO, Win Lock, Mac Mode, WASD / Arrow Swap, preserving `rgb_area`), all in `madctl::draft` (34 draft tests / 54 library tests, `NOT YET VERIFIED` badges). Tested read-only on the real keyboard (2026-12-01)
  - [ ] Milestone 7: Backups, Help guides, app icon, one .exe in `D:\Madlions\` (then retire egui window with owner OK)
- [ ] App icon, version info, single-file release build
  - [x] Version info in the exe (name, description, version) (2026-12-01)
  - [x] Release builds work: `fxc.exe` from Microsoft's SDK NuGet package, no full SDK or MSVC (2026-12-01)
  - [ ] App icon, one .exe in `D:\Madlions\` replacing the egui window
- [x] Unsaved-changes indicator and Apply / Revert (new window: dots on changed keys, "N unsaved changes", review before writing) (2026-12-01)
- [x] ~~Re-check the 21 stock effect descriptions against the real lighting~~ *(skipped 2026-12-01 — superseded by Phase 8's custom RGB engine)*

## Phase 6: Map the firmware and the hardware (biggest goal)

Aim: know exactly how the firmware drives the hardware, so the firmware itself
can be fixed or improved. Research only reads; nothing is flashed until
Phase 6's recovery plan is proven.

- [x] Identify the hardware: MCU, hall sensors, analog multiplexers, LED driver, USB PHY (firmware disassembly + physical PCB macro photos, 2026-12-01)
  - [x] From stock v1.01 binary disassembly (2026-12-01): **Artery `AT32F405xC`** (Cortex-M4F, 196 MHz from 12 MHz HEXT, 256 KB Flash / 96 KB SRAM, native USB 2.0 HS PHY `OTGHS1`), single **Awinic `AW20216S`** SPI3 RGB driver (`PC8`/`PC9`/`PC10–12`), `TMR2` 32 kHz / 4 kHz Hall scan (`PB3/PB4/PB5` 8-state muxes × 9 `ADC1` inputs + 3 rail monitors)
  - [x] Physical PCB photo verification completed (2026-12-01; 10 curated macro photos archived in vault `Hardware/images/`):
    - [x] Photo 1: PCB revision **`61TR_8K_REV2.0`** (`20241129`) back-side overview
    - [x] Photo 2: `U2` LQFP64 (16 pins/side) custom-marked **`V6T50C-7` / `2H06M 2546`** (`AT32F405RCT7`) + `"14"` paint mark
    - [x] Photo 3: `X1` confirmed **`12.000 MHZ`** crystal (confirms 196 MHz PLL & native USB-C ROM DFU)
    - [x] Photo 4: `U34` QFN-44 marked **`BFWH` / `AAE9`** = **Awinic `AW20216S`**; `U20`/`U21` TSSOP-16 marked **`NMU1308`** = **Nexperia `NMUX1308PW`** 8:1 analog muxes
    - [x] Photo 5: SOT-23-3 Hall sensors (`AU…`) marked **`512`**, 4-pin passive RGB LEDs (`+`/`R`/`G`/`B`), dedicated filtered LDOs (`U30`/`U32`/`U33`)
    - [x] Photo 6: **4-hole gold SWD header `J2`** beside `U2`, **`103` `BOOT0` pull-down resistor** above Pin 60, labeled `3.3V`/`VCC`/`GND`/`DP`/`DN`/`RGB_V` pads + USB-C ESD (`D2`/`D3`, `R2`/`R3` 5.1 kΩ)
- [x] Bootloader: mapped from `hub.f.gg` and v1.01 binary (2026-12-01) — true PID is **`373B:210D`** (`hub.f.gg` has a `210B` copy-paste bug); entered via `96 96 96 98` (and undocumented AT32 ROM DFU `96 96 96 96` → `0x1FFFA400`), both of which wipe QMK EEPROM + EasyFlash first; 64-byte `_IapPackage` (`AA 01`/`02`/`03`/`96`) on `0x00FF/0x01`
- [x] Firmware update path: decoded `hub.f.gg` (`_DuckBreadUpgrade`, `IapFileInfo` 14-byte header + raw ARM payload + `0x55555555 - sum` checksum, unencrypted & unsigned; `_UpgradeFile`/`0xFF02` is for Compx mice) and located `api-hub-cloud.atk.pro` / `bpcdn.atkgear.com` / `cdn.atk.pro` endpoints (2026-12-01)
- [x] Official stock firmware v1.01 acquired offline and SHA-256 hashed (`research/firmware/stock/MAD60HE_V2_Ultra_V101_stock.bin`, `78,742` B, SHA-256 `6e7a8ddb...`; raw payload `app_0x08010000.bin`, `78,724` B, SHA-256 `c6693723...`) (2026-12-01)
- [x] Static analysis of v1.01 binary: full 256 KB flash map, startup/196 MHz PLL, USB HS descriptors, 32 kHz/4 kHz ADC+mux scan, `AW20216S` SPI3 LED driver, and Ghidra import guide (`research/firmware/binary-analysis.md`; optional Ghidra deep dive for DKS/SOCD state machines remains) (2026-12-01)
- [x] Hall-effect pipeline in firmware: analytic rational float32 switch curves extracted for types `0..9` (`research/firmware/switch-curves.json`), **types `10` & `11` NULL-vtable dead-key bug** found & blocked in `madctl`/`leiifa60-he`, Competitive mode (`0x1E`) confirmed UI-only + `< 3.00 mm` RT `0.02 mm` floor, False-touch (`0x1D`) `> 3.34 mm` snap (2026-12-01)
- [x] Settings storage & wear mapped: `0x08008000..0x0800FFFF` (32 KB EasyFlash V4.1.0 append-only ENV) + `0x0803C000..0x0803FFFF` (16 KB QMK wear-leveling EEPROM backing 8 KB logical EEPROM) (2026-12-01)
- [x] QMK/Vial GPL lineage confirmed (2026-12-01): real `vial-qmk` (proto v6, embedded LZMA `vialrgb` JSON) + ChibiOS + EasyFlash V4.1.0 by **Shenzhen Yizhita Technology Co., Ltd.** (VID `373B`); **zero GPLv2 source published** (`peppapighs/libhmk` already has an `at32f405xx` port for Phase 7/8; never flash V1 `unmad-firmware`/`zhek`)
- [ ] Recovery plan before any flashing: stock image hashed `[x]`, full settings backup taken `[x]`, documented in vault `Firmware/Recovery plan.md` `[x]`; hardware SWD FAP check + 32 KB bootloader dump (`0x08000000..0x08007FFF`) and `BOOT0` ROM DFU (`2E3C:DF11`) entry/exit test still to do `[ ]`
- [x] Recorded in the Obsidian vault (`mad60he v2 ultimate Guidance`: `Bootloader and update protocol.md`, `Firmware binary analysis.md`, `Recovery plan.md`, `Hardware overview.md`, `PCB photo guide.md`, `Firmware research plan.md`) (2026-12-01)
- [x] Hardened `madctl` / `leiifa60-he` safety from Phase 6 findings: blocked broken switch types `10` & `11` on HE 1.01, and blocked `96 96 96 xx` (IAP/DFU/reset wipe) and `03 96 96` (factory QC mode) in `proto::check_raw_safety` and `Keyboard::xfer` (2026-12-01)

## Phase 7: Full understanding → better features, performance, stability

- [x] Measure: scan rate, latency, jitter, sensor noise per key — Stock HE 1.01 baseline captured read-only (`research/benchmarks/stock-he-1.01-baseline-2026-12-01.json` + settings backup): `8 kHz` USB HS (`376 µs` RTT p50), `4 kHz` Hall scan, `1,229` mean calibrated ADC span (`351.2 cnt/mm`), `±5/±8` ADC deadband & `1.00 ms` 9-tap filter lag confirmed (2026-12-01)
- [ ] Research automatic switch detection: record full sensor curves during slow presses and look for a pattern that tells 3.5 mm from 4 mm switches (2026-12-01, all 61 keys: 4 mm switches swing 1341-1399, factory 1096-1338, one Raptor 1341 and one 1259; swing overlaps, so it can only flag keys to check)
- [ ] Proper travel curve for the 4 mm switches instead of reusing a 3.5 mm or 4.0 mm table
- [ ] Noise filtering and temperature drift handling
- [ ] **Real Competitive Mode (Wooting Tachyon-style)** instead of stock HE 1.01's cosmetic UI-only `0x1E` flag:
  - Disable/freeze RGB animations (and block dynamic effects like Phase 8's live RT depth display while on) so `SPI3` LED updates never add scan jitter
  - Boost Hall scan rate from stock 4 kHz toward true 8 kHz to match 8 kHz USB HS polling, and unlock true `0.01 mm` RT steps across the travel range (removing HE 1.01's hidden `< 3.00 mm` `0.02 mm` clamp)
  - Soft default brightness cap (e.g. 70 % for power/rail stability & lower Hall sensor noise) with an explicit unlock toggle for 100 % on capable USB-C cables
- [ ] **Wooting-class feature set (`libhmk` Option 2)**: multiple onboard profiles, Continuous Rapid Trigger, Rappy Snappy, SOCD / Snappy Tappy, DKS, Tap-Hold, Toggle, Analog Gamepad / XInput joystick output with custom curves
- [ ] **Dynamic / Extra Layers (`Add Layer +`)** beyond stock HE 1.01's fixed 4 layers (Win Base/Fn, Mac Base/Fn): user-created extra Fn layers (`Fn Layer 1`, `Fn Layer 2`, `Fn Layer 3`, `Fn Lock`) managed from the `LAYERS` sidebar rail in `Leiifa60 HE`
- [ ] Fix confirmed firmware bugs & add features the hardware can do (note: **low-profile switch types 10 & 11 will NOT be implemented** — out of scope for this board; kept blocked in `madctl`/`leiifa60-he` and documented on record only)
- [ ] Custom or patched firmware build (`peppapighs/libhmk` `at32f405xx` at `0x08010000` with Page-0 self-CRC32, WDT + `wdtrstf` + crash cookie, NMI/HardFault auto-bootloader, dual 12 s / 45 s Stage 1 fallback, and flash lower-bound lock):
  - [x] Stage 0 & Stage 1 Build #1 offline build + 6-finding safety audit fix + disassembly & `mad60_iap_flash dry-run` verification (`firmware/builds/mad60he-v2-stage1-bringup-iap.bin`, `25,272` B / 13 pages, RAM-only zero flash writes) (2026-12-01)
  - [x] Checkpoint B stock-only USB flasher round-trip proof **PASSED ON HARDWARE**: entered `373B:210D`, flashed golden `MAD60HE_V2_Ultra_V101_stock.bin` (`39` pages / `1,461` packets), rebooted cleanly to Stock HE 1.01 (`373B:1122`), and restored all settings from `backups/pre-checkpoint-b-2026-12-01.json` (2026-12-01)
  - [x] Checkpoint C Stage 1 Bring-Up Build #1 custom firmware **PASSED ON HARDWARE (FIRST TRY!)**: flashed `mad60he-v2-stage1-bringup-iap.bin` (`13` pages / `469` packets), booted 216 MHz + USB HS `373B:1123` (`MAD60 HE V2 (libhmk)`), replied `libhmk ALIVE! firmware_version=0x0108`, returned cleanly to `373B:210D` via `COMMAND_BOOTLOADER`, and reverted cleanly to Stock HE 1.01 + restored settings (2026-12-01)
  - [x] Checkpoint D Stage 2 (true `~8,237 Hz` Hall-effect scanning @ `27.0 MHz` in-spec ADC, real typing, Rapid Trigger, XInput, wear-leveled flash persistence `0x0802E000..0x0803FFFF`) **LIVE ON HARDWARE (FIRST TRY!)**: flashed `mad60he-v2-stage2-hall8k-iap.bin` (`17` pages / `644` packets), formatted 72 KB WL store cleanly, enumerated `373B:1123`, `analog-info` verified all **61/61 live Hall sensors** at rest (`adc_range=[941..1082]`, `max_dist=5/255`, zero ghost presses), owner confirmed live typing works, and reverted cleanly back to Stock HE 1.01 + restored settings (2026-12-01)
  - [x] Checkpoint E Stage 4+5 Final Custom Firmware **PASSED ON HARDWARE (FIRST TRY!) + BEFORE/AFTER BENCHMARK COMPLETE (2026-12-01)**: flashed `mad60he-v2-stage4-rgb-iap.bin` (`39,956` B / 20 pages / 742 packets, checksum `0x5519D68B`, Page-0 CRC32 `0xE0843F72`), verified 61/61 Hall sensors, 4-profile switching (`P1 -> P2 -> P1`), all 8 custom Wootility RGB presets, Live RT Depth Glow, Real Tachyon Mode, and debounced flash persistence. **Live Benchmark (`research/benchmarks/custom-libhmk-benchmark-2026-12-01.json`) vs Stock HE 1.01:** `~8,237 Hz` Hall scan (**2.06×** stock's 4 kHz), USB RTT jitter **`10.88 µs`** vs **`190.62 µs`** (**17.5× steadier!**), worst-case USB spike **`469.6 µs`** vs **`4,215.3 µs`** (**9.0× lower!**), 61-key readout **`888` sweeps/s** vs **`130.4` sweeps/s** (**6.8× faster!**), raw rest sensor noise **`0.855` cnt SD (`2.4 µm`)** with zero deadband and zero measurable jitter from 60 FPS `6.75 MHz` `SPI3` DMA RGB!
- [x] **Complete Wootility-Style Custom `libhmk` Studio & Safe 3-Way Firmware Switcher in `Leiifa60 HE`** (built & unit-tested offline, 2026-12-01): `madctl::iap` + full `madctl::libhmk` client (**66/66 library tests passing**), live USB mode detection, Safe 3-Way Firmware Switcher with confirmation modal + auto backup/restore, and full Custom `libhmk` Studio pages (leaving Stock HE 1.01 100% untouched!): **Quick** (4-Profile switcher + 1-click Esports/Balanced/Typing/Analog presets), **Actuation & Rapid Trigger** (true `0.01 mm` resolution + Continuous RT), **Layered Lighting Studio** (8 custom presets, Base Layer Off/Solid/Gradient/Lossless 24-bit Per-Key Paint, 4-slot Stackable Effect Stack, Real Tachyon Mode, 70%/100% rail cap), **Remap** (4 Profiles × 4 Layers + Analog Gamepad XInput + 128-Node Hardware Macros), and **Advanced Keys** (32 slots/profile: Rappy Snappy, SOCD, 4-stage DKS, Tap-Hold, Toggle)

## Phase 8: Custom firmware RGB engine (after Phase 7)

The stock HE 1.01 firmware only runs one of 21 fixed effects at a time (Global Brightness, Speed, one Main RGB colour, and per-key colours in Custom mode). Once custom/patched firmware is working in Phase 7 (dynamic effects automatically pause when Phase 7's Tachyon-style Competitive Mode is enabled):

- [x] Layered RGB engine: Base Layer + 4 stackable Effect Layers (multiple effects running together + debounced wear-leveled flash persistence, live on hardware 2026-12-01)
- [x] Per-effect parameters: Direction (L->R, R->L, T->B, B->T, Radial), Width, Speed, Opacity, Blend Mode, and Base Brightness (70% safe cap + 100% unlock, live 2026-12-01)
- [x] Live Rapid Trigger depth display on the LEDs (RT depth glow, automatically paused in Real Tachyon Mode, live 2026-12-01)
- [x] Built-in lighting themes / presets in Leiifa60 HE matching the new firmware engine (8 Wootility-style custom-only presets + Layered Lighting Studio, live 2026-12-01)
- [x] **Firmware `v2.09` Caps Lock & Fn Layer RGB Indicators + Empirical Codebase Trim (2026-12-03):** Single Layer Color & Automatic Smart Groups (`Nav`, `F-Keys`, `Media`, `Sys/Profiles`), Active Profile `#FFFFFF` highlight, Tachyon-safe event-driven updates (`0 Hz` idle `SPI3`), `0xEA`/`0xEB` + separate `"IND1"` WL record (`RGB_WL_ADDR + 256`), Lighting Studio Indicators UI + Live Keyboard Preview, and `34,952 → 23,358` Rust `src/` LOC (`−33.2%`, `79/79` tests, `0` warnings, `v2.09` offline-verified PASS)

## Phase 9: Web configurator & safe WebHID firmware flasher (planned)

Aim: a zero-install, static HTTPS **WebHID** version of `Leiifa60 HE` (hosted free on GitHub Pages or Cloudflare Pages) with feature parity to the desktop studio and a maximum-safety onboarding flow for Stock users.

- [ ] **9.1 Web app scaffolding & free HTTPS hosting**: Vite + TypeScript SPA with automated deploy to GitHub Pages (`*.github.io`) or Cloudflare Pages (`*.pages.dev`)
- [ ] **9.2 WebHID connection & firmware detector**: Detect `373B:1122` (Stock HE 1.01), `373B:1123` (Custom `libhmk`), and `373B:210D` (DuckBread IAP Recovery), with Chromium/HTTPS check and auto-reconnect
- [ ] **9.3 Maximum-safety firmware onboarding & recovery flow**: Mandatory Stock settings JSON backup before `96 96 96 98`, direct official Stock HE 1.01 `.bin` download option (hardware IAP is write-only over USB), full client-side `IapFileInfo` + `0x08010000` lock + Page-0 `MD60` CRC32 verifier, Wake Lock + Battery + `beforeunload` guards, guided `1122 → 210D → 1123` WebHID flow, and `210D` recovery mode
- [ ] **9.4 Full Custom `libhmk` Web Studio parity**: Read live config on `373B:1123` (`0xFFAB/0x00AB`) for Quick Settings, Actuation/Continuous RT, Switch travel/calibration, Layered RGB + v2.09 Indicators, Remap/Macros, 32-slot Advanced Keys, Analog Gamepad, and 4-profile Backups
- [ ] **9.5 End-to-end hardware verification & launch**: Verify full round-trip on real hardware in Chrome & Edge
