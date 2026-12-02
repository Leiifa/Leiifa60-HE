# MADLIONS MAD60 HE V2 — Hardware, MCU/Sensors, Recovery & GPL Lineage Findings

> **Research Scope & Discipline**
> - **Zero hardware interaction**: All findings below come strictly from public sources, official vendor web-driver bundles (`hub.f.gg`), official CDN firmware binaries, datasheets, and open-source repositories. The physical keyboard was never probed.
> - **Primary discovery**: Unlike **MAD60 HE V1** (which uses a **Geehy APM32F405/407** with a muxless 14×5 matrix), **MAD60 HE V2 Ultra (`373B:1122`, HE firmware `1.01`)** switched silicon to an **Artery Technology AT32F405xC** (256 KB Flash, 96 KB SRAM, 216 MHz Cortex-M4F, integrated USB 2.0 High-Speed 480 Mbit/s PHY) with a **9-channel ADC / analog-multiplexed** Hall-effect matrix — and its stock binary is **confirmed compiled from `vial-qmk` + ChibiOS + EasyFlash 4.1.0** with no published GPLv2 source code.

---

## 1. Verification Summary: Confirmed vs. Probable / Unconfirmed

### Confirmed (Direct Primary Evidence)

| Fact | Confirmed Value / Finding | Primary Evidence / Source |
|---|---|---|
| **USB VID Owner** | **Shenzhen Yizhita Technology Co., Ltd.** (深圳市一智达科技有限公司) | [the-sz.com VID `0x373B`](https://the-sz.com/products/usbid/index.php?v=0x373B), FCC grantee [`2BE9P`](https://fccid.io/2BE9P), and USB Manufacturer string `'Shenzhen Yizhita Technology Co., Ltd'` at `0x08022AFA` inside `MAD60HEV2_Ultra_V101.bin` |
| **Official Stock Firmware Binary (V2 Ultra 1.01)** | `MAD60HEV2_旗舰版_V101.bin` (78,742 bytes; raw image 78,724 bytes; **SHA-256**: `6E7A8DDB4CDFA0798D9AD3060FD60337CDB41596906E187705D4A49B25D5C6EA`) | Cataloged in [`https://cdn.atk.pro/device/download/verb/firmwareFgg.json`](https://cdn.atk.pro/device/download/verb/firmwareFgg.json); hosted at [`https://cdn.atk.pro/device/download/keyboard/mad60/MAD60HEV2_%E6%97%97%E8%88%B0%E7%89%88_V101.bin`](https://cdn.atk.pro/device/download/keyboard/mad60/MAD60HEV2_%E6%97%97%E8%88%B0%E7%89%88_V101.bin) |
| **MAD60 HE V2 MCU Family & Flash Tier** | **Artery Technology AT32F405xC** ("Yateli" / 雅特力): ARM Cortex-M4F, up to 216 MHz, **256 KB Flash** (2 KB sectors), **96 KB SRAM** (expandable +6 KB), **integrated on-chip USB 2.0 High-Speed (480 Mbit/s) PHY** (`OTGHS` at `0x40040000`) | Direct machine-code evidence in `MAD60HEV2_Ultra_V101.bin`: Flash size reg `0x1FFFF7E0` (`0x08019DF0`), Artery System BootROM `0x1FFFA400`/`0x1FFFA404` (`0x08016E90`), top-of-SRAM `0x20017FFC`/`0x20018000` (`0x08016D8C`, `0x08016E24`), 7-ch DMA1/DMA2 + DMAMUX1 (`0x40026104/08/0C` at `0x08022E10`), flash geometry `0x00000800` sector / `0x00040000` total (`0x08022DF8`), `OTGHS` `0x40040000` IRQ 77 (`0x080208F8`), and 480 Mbit/s 8 kHz enumeration (`bInterval=1` microframe). Confirmed identical silicon family in `MAD68HEV2_旗舰版_V103.bin` (`373B:1125` / boot `373B:2110`). |
| **MAD60 HE V1 MCU Family (Critical Contrast)** | **Geehy APM32F405 / APM32F407** (STM32F405-compatible Cortex-M4F, 168 MHz, 512 KB–1 MB Flash in 128 KB sectors, 128 KB SRAM + 64 KB CCM, on-chip HS USB UTMI PHY `OTG_HS2` on `PB14`/`PB15`) | Independently confirmed on hardware by [thienanbeou/unmad-firmware `NOTES.md`](https://github.com/thienanbeou/unmad-firmware/blob/unmad/keyboards/mad60he/NOTES.md) (`373B:105D`, System ROM `"Geehy"` / `"APM32 ISP DFU mode"`, `DBGMCU_IDCODE 0x0009A413`), [JiapengLi/zhek `ABOUT-ZH.md`](https://github.com/JiapengLi/zhek/blob/main/doc/ABOUT-ZH.md) (`373B:1054`, pyOCD confirmed `APM32F407`, custom Madlions silkscreen), and binary inspection of `MAD60HE_RGB_V105.bin` (`0x1FFF7A22`, `0x2001FFFC`, `0x08020000`, 8-stream DMA). |
| **V2 USB Descriptors** | VID `373B`, PID `1122`, `bcdUSB 0x0200`, `bMaxPacketSize0 64`; 3 HID interfaces: IF0 boot kbd (`EP 0x81`, 8 B, `bInterval=1`), IF1 VIA/vendor config (`EP 0x82`/`0x03`, 32 B, `bInterval=1`), IF2 NKRO/media (`EP 0x84`, 32 B, `bInterval=1`). Strings: `'Shenzhen Yizhita Technology Co., Ltd'`, `'MAD60 HE V2'`, `'MAD HE'`. | Extracted directly from `MAD60HEV2_Ultra_V101.bin` at `0x08022A3B`–`0x08022B82`. |
| **V2 Application Flash Base & Settings Area** | App linked at **`0x08010000`** (`Reset = 0x0801031D`); EasyFlash v4.1.0 settings start at **`0x08008000`**; Bootloader vector table at **`0x08000000`** | Extracted directly from `MAD60HEV2_Ultra_V101.bin` (`0x08010000`, `0x08014744`, `0x08016E24`, `0x08022DF8`). |
| **V2 Bootloader PID Discrepancy** | `hub.f.gg` filter maps `0x1120`/`0x1121`/`0x1122` to `boot: 373B:210B`, **but** the official `MAD60HEV2_Ultra_V101.bin` header declares **`boot = 373B:210D`** (and `hub.f.gg`'s global boot list includes `210B`, `210C`, `210D`). | Deobfuscated [`https://hub.f.gg/assets/index-D9yt26aK.js`](https://hub.f.gg/) vs. 14-byte container header of `MAD60HEV2_Ultra_V101.bin` (`373B 1122 373B 210D 01 01 00013384`). |
| **V2 Firmware Container Format** | 14-byte big-endian header (`normal_vid`, `normal_pid`, `boot_vid`, `boot_pid`, `major`, `minor`, `img_len`) + raw ARM binary + 4-byte checksum `0x55555555 - sum(image)`. *(Note: the `_UpgradeFile` / `0xFF02` class in `hub.f.gg` is for **mice**, not MAD60 HE keyboards.)* | Verified CRC match (`0x54DA063E`) on `MAD60HEV2_Ultra_V101.bin` and cross-checked with [`fwtool.py`](https://github.com/thienanbeou/unmad-firmware/blob/unmad/keyboards/mad60he/tools/fwtool.py) & `hub.f.gg` bundle. |
| **V2 ADC Pin Assignment** | 9 `ADC1` input pins: **`PB1`, `PC5`, `PA0`, `PA1`, `PA2`, `PA3`, `PA5`, `PA6`, `PA7`** (`0x080219D0`), followed immediately by 8-entry `(row, col)` channel lookup tables (`0x080219F4`). | Extracted from ChibiOS `ioline_t` table in `MAD60HEV2_Ultra_V101.bin`. |
| **Firmware Lineage (QMK + Vial + ChibiOS + EasyFlash)** | **100% confirmed `vial-qmk` + ChibiOS + `armink/EasyFlash` v4.1.0**. | Embedded XZ-compressed Vial keyboard definition JSON (`0x0802276A`, 807 bytes, `"lighting":"vialrgb"`, 5×14 matrix), QMK tap-dance strings (`on_dance: ID=%d`, `on_dance_finished_tgl`), QMK `g_led_config` (`0x0802311E`/`0x0802319C`), QMK 16-bit keymap (`0x0802238E`), ChibiOS `" main"`/`"idle"`/`"DMA failure"`/`at32_dma_streams`, and EasyFlash 4.1.0 strings (`ef_ar_cfg`, `ef_dks_cfg`, `ef_sta_cfg`, `ef_gdmc_cfg`, `ef_rs_socd_cfg`). |
| **GPL Source Code Publication** | **None published** on GitHub or Gitee by Shenzhen Yizhita, MADLIONS/FGG, ATK, or VGN; not currently listed in upstream QMK `docs/license_violations.md`. | GitHub/Gitee search + direct check of [`qmk/qmk_firmware/docs/license_violations.md`](https://github.com/qmk/qmk_firmware/blob/master/docs/license_violations.md). |

### Probable / Unconfirmed (Requires Owner's PCB Photo or Safe Post-Backup SWD Read)

| Item | Probable Value | Why Unconfirmed / What to Verify |
|---|---|---|
| **Exact AT32F405 Package & Silkscreen** | **`AT32F405RCT7`** (LQFP64) or **`AT32F405RCU7`** (QFN64), possibly custom laser-marked by Madlions (as seen on V1). | Binary accesses `GPIOD` (`0x40020C00`), ruling out 48-pin (`C`/`K`) packages which lack `PD2`; 64-pin (`R`) matches `GPIOA/B/C/D/F` without `GPIOE`. Exact package and silkscreen need PCB photo. |
| **External Crystal Frequency (`HEXT`)** | **12 MHz** (or 12 MHz-divisible crystal). | AT32F405 datasheet requires a 12 MHz reference for the integrated `OTGHS` PHY and ROM `OTGHS` USB DFU; verify metal crystal marking on PCB. |
| **Analog Multiplexers** | **8–9 × 8:1 analog mux ICs** (e.g., `74HC4051`, `RS2251`, `SGM4851`, or `BL1551` in TSSOP-16/QFN-16) feeding the 9 `ADC1` pins. | Inferred from the 9-pin ADC array + 8-slot `(row, col)` tables in `MAD60HEV2_Ultra_V101.bin` (`0x080219D0`–`0x08021A30`). Exact IC count, part number, and 3 mux select GPIOs (`S0`/`S1`/`S2`) need PCB inspection or full Ghidra disassembly. |
| **Linear Hall-Effect Sensors** | 61 × SOT-23-3 / DFN-3 linear analog Hall sensors (common Chinese HE keyboard parts: e.g., `SL353`/linear variants, `MT9xxx`, `OCS`, `CC6xxx`, `AH49E`/`SS49E` class, or house-marked linear Hall ICs). | No public MAD60 HE V2 macro PCB teardown identifies the SOT-23 silkscreen code. Needs macro PCB photo. |
| **RGB LEDs & Driving Method** | 61 × south-facing addressable WS2812-protocol RGB LEDs (likely `WS2812B` / `SK6812MINI-E` / `XL-3528` class), driven via **`PC9` (`TIM3_CH4` DMA)** or **`SPI3`**, with **`PC8`** possibly controlling LED power FET or second strip. | `MAD60HEV2_Ultra_V101.bin` references `TIM3`, `SPI3`, `PC9`/`PC8` (`0x0801B9AC`), and 61-LED QMK `g_led_config` snake layout. Exact LED package and driver circuit need PCB photo + disassembly. |
| **USB ESD & Power Regulation** | USB-C ESD array (e.g. `USBLC6-2SC6` / `SRV05-4`) + 5 V → 3.3 V LDO/buck (e.g. `AMS1117-3.3` / `ME6211` / `SY8088`) + separate low-noise LDO for Hall sensor `AVDD`. | Standard practice for HE boards; exact parts need PCB photo. |
| **SWD / BOOT0 / UART Test Pads** | `SWDIO` (`PA13`), `SWCLK` (`PA14`), `GND`, `3V3`, `NRST`, and `BOOT0` pads on PCB underside; optional debug UART pads. | Pin locations on PCB are undocumented publicly for V2; must locate visually on PCB photo. |
| **Stock Bootloader Hardware Key Combo & Readout Protection (FAP)** | Stock V1 vendor bootloader had **no** Esc-at-plug-in combo and had RDP Level 0 (unlocked). V2 stock bootloader behavior and AT32F405 **FAP (Flash Access Protection)** state are **unverified**. | Do not assume Esc or Space+B enters bootloader on V2, and verify FAP over SWD before erasing anything. |

---

## 2. Detailed Hardware Identification (MAD60 HE V2 vs. V1 & Sibling `373B` Boards)

### 2.1 The Critical V1 → V2 Silicon & Architecture Split

A major pitfall in public MAD60 HE research is that **two completely different MCU architectures** share the `MAD60 HE` name, VID `373B`, and `hub.f.gg` `DuckBread` controller:

| Attribute | **MAD60 HE V1** (`1053` / `1054` / `105D`) | **MAD60 HE V2 Ultra** (`1122`, this board) & **MAD68 HE V2** (`1125`) |
|---|---|---|
| **MCU** | **Geehy APM32F405 / APM32F407** (STM32F405 clone) | **Artery Technology AT32F405xC** (likely `AT32F405RCT7`, LQFP64) |
| **Core & Max Clock** | ARM Cortex-M4F, 168 MHz | ARM Cortex-M4F, up to **216 MHz** |
| **Flash Size & Erase Granularity** | 512 KB–1 MB; **128 KB sectors** (app in sectors 5–7) | **256 KB** (`0x00040000`); **2 KB pages/sectors** (`0x00000800`) |
| **SRAM** | 128 KB (`0x20000000..0x2001FFFF`) + 64 KB CCM | **96 KB** (`0x20000000..0x20017FFF`, +6 KB configurable) |
| **USB High-Speed PHY** | Integrated on-chip UTMI HS PHY (`OTG_HS2` on `PB14`/`PB15`) | Integrated on-chip USB 2.0 HS 480 Mbit/s PHY (`OTGHS` at `0x40040000`, `PB14`/`PB15`), **no external ULPI chip** |
| **DMA Controller** | 2 × 8 streams (IRQ 11–17 + 47; 56–60 + 68–70) | 2 × 7 channels + **DMAMUX** (`0x40026104..`, IRQ 11–17; 56–60 + 68–69) |
| **Flash Size Reg / Boot ROM** | `0x1FFF7A22` / `0x1FFF0000` (OTG_FS only — unreachable on PCB!) | `0x1FFFF7E0` / **`0x1FFFA400`** (20 KB; supports `OTGFS1` **and** `OTGHS1` USB DFU!) |
| **App Base / Bootloader Magic** | `0x08020000` / `0x96969696` @ `0x2001FFFC` | **`0x08010000`** / `0x96969696` @ **`0x20017FFC`** |
| **Hall Matrix Architecture** | **No muxes**: 14 active-low GPIO columns × 5 `ADC1` rows (`PA0/1/2/3/7`) | **Multiplexed**: **9 `ADC1` channels** (`PB1, PC5, PA0–3, PA5–7`) × 8-slot channel tables (probable 8:1 analog muxes) |
| **LEDs** | 61 × WS2812 on `PC9` (`TIM3_CH4` DMA) | 61 × WS2812-type (`g_led_config` snake layout; `PC9`/`PC8`, `TIM3`/`SPI3` referenced) |
| **Vendor Bootloader PID** | `201F` (`1053`), `2020` (`1054`), `2028` (`105D`) | `210B` (`hub.f.gg` filter) vs. **`210D`** (`MAD60HEV2_Ultra_V101.bin` header); `2110` on MAD68 V2 (`1125`) |
| **Compatible Open Firmware** | `unmad-firmware` (libhmk fork), `zhek` | **DO NOT FLASH V1 BINARIES!** Use `peppapighs/libhmk` `at32f405xx` port as starting point. |

> **Warning for Phase 6 / Phase 7**
> **Never** flash `unmad-firmware`, `unmad-bootloader`, `zhek`, or any MAD60 HE V1 `.bin` onto the MAD60 HE V2. Even though both use the same 14-byte container header and `DuckBread` VIA/vendor HID protocol, they target completely different MCUs, flash layouts, SRAM bounds, and matrix wiring.

### 2.2 Sibling VID `373B` `DuckBread` Board Matrix (`hub.f.gg`)

From `hub.f.gg` (`index-D9yt26aK.js`) and [`acciaw/OpenMAD/src/mad68/devices.py`](https://github.com/acciaw/OpenMAD/blob/main/src/mad68/devices.py), the `DuckBread` controller family spans 25+ VID `373B` boards:

- **60% V1 (5×14, 4 layers)**: `0x1053` MAD60 HE (`boot 0x201F`), `0x1054` MAD60 HE RGB (`0x2020`), `0x1055` MAD60 HE Ultra (`0x2021`), `0x1056` MAD60 HE Limited (`0x2022`), `0x105D` MAD60 Limit (`0x2028`), `0x10AD` MAD60 Pro (`0x2053`), `0x10F6` MAD Light 60 HE (`0x2085`), `0x110B` MAD63 HE (`0x2102`).
- **60% V2 (5×14, 4 layers)**: `0x1120` MAD60 HE V2 (`boot 0x210B`), `0x1121` MAD60 HE V2 RGB (`0x210B` in JS / likely `0x210C` in fw), **`0x1122` MAD60 HE V2 Ultra** (`0x210B` in JS / **`0x210D`** in official V1.01 `.bin` header), `0x112A` Z60 (`0x2115`).
- **65%/68% V1 & V2 (5×15, 4 layers)**: `0x1057`–`0x105A` MAD68 HE variants (`0x2023`–`0x2026`), `0x10A3`/`0x10A4`/`0x10A9`–`0x10AB` NANO68/FIRE68 (`0x204A`–`0x2052`), `0x1123`/`0x1125` MAD68 HE V2 (`0x210E`/`0x2110`), `0x1136` Z68 (`0x2121`), `0x1139` MAG68 (`0x2124`), `0x1144` MAD Light 68 HE (`0x212D`).
- **Macropad (5×6)**: `0x107D` MAD Smart (`0x2035`).

Note also from `fwtool.py` (`DuckBread.startUpgradeBySector, the path for non-Yateli MCUs`): the vendor's web driver codebase explicitly distinguishes **"Yateli" (雅特力 = Artery AT32)** 2 KB page-erase boards from **non-Yateli (APM32/STM32F4)** 128 KB sector-erase boards.

---

## 3. QMK / Vial GPL Lineage & Corporate / OEM Ecosystem

### 3.1 Who Owns USB VID `373B` and Runs `hub.f.gg`?

- **USB Vendor ID `0x373B`**: Registered to **Shenzhen Yizhita Technology Co., Ltd.** (深圳市一智达科技有限公司) — confirmed via [the-sz.com USB ID Database](https://the-sz.com/products/usbid/index.php?v=0x373B), FCC grantee [`2BE9P`](https://fccid.io/2BE9P) (covering ATK/VXE wireless mice and keyboards such as ATK Blazing Sky and ATK Yogo 75), and the USB manufacturer descriptor inside `MAD60HEV2_Ultra_V101.bin`.
- **Shared VGN / ATK / VXE / FGG / MADLIONS Backend**: Deobfuscation of `https://hub.f.gg/` reveals that MADLIONS / FGG ("Fierce Gaming Gear") shares its entire backend infrastructure with the **VGN / ATK / VXE / Dianxing (点星)** gaming peripheral group:
  - Firmware index: `https://cdn.vgn.cn/device/download/verb/firmwareFgg.json` (mirrored on `https://cdn.atk.pro/device/download/verb/firmwareFgg.json`)
  - Device presets: `https://cdn.atk.pro/device/download/presets/...`
  - Cloud firmware API: `https://api-hub-cloud.atk.pro/firmware/<vid_dec>/<boot_pid_dec>/<firmwareMark>/list`
  - Binary CDN: `https://bpcdn.atkgear.com/hub-cloud/file/...`
  - Customer support form in `hub.f.gg`: `https://dianxing.feishu.cn/share/base/form/...`
- **Relation to Rongyuan (融圆)**: Rongyuan is a separate Chinese peripheral ODM/solution house (known e.g. for the `RY5088` AT32F405 wireless HE module used by MonsGeek/Akko). While ATK/FGG share supply-chain conventions and also adopt Artery AT32F405, VID `373B` belongs directly to **Shenzhen Yizhita Technology Co., Ltd.**, not Rongyuan.

### 3.2 Proof That MAD60 HE V2 Firmware Is `vial-qmk` (Not a Clean-Room Reimplementation)

Static inspection of the official `MAD60HEV2_Ultra_V101.bin` (`0x08010000` load base) provides conclusive proof that the firmware is compiled directly from **`vial-qmk` + ChibiOS + `armink/EasyFlash`**:

1. **Embedded Vial XZ Keyboard Definition (`0x0802276A`, 1,322 bytes compressed → 807 bytes JSON)**:
   Decompressing the `FD 37 7A 58 5A 00` (`7zXZ`) stream at `0x0802276A` yields the exact Vial keyboard JSON:
   ```json
   {"matrix":{"rows":5,"cols":14},"lighting":"vialrgb","layouts":{"keymap":[...]}}
   ```
   `"lighting":"vialrgb"` is a Vial-specific schema identifier from `vial-qmk` (GPLv2+).
2. **QMK / Vial Code & Data Structures**:
   - Tap-dance format strings (`0x08022309`–`0x08022759`): `'on_dance_finished_tgl %d: cnd=%d int=%d pressed=%d'`, `'on_dance_reset_tgl %d: cnd=%d int=%d pressed=%d'`, `'on_dance: ID=%d'`.
   - QMK 16-bit keymap table (`0x0802238E`: `KC_ESC`, `KC_1`, `KC_2`, `KC_3`, `KC_4`, …).
   - QMK `g_led_config` LED coordinate points (`0x0802311E`) and LED flags (`0x0802319C`) for the 61-key snake layout.
   - VIA protocol 9 (`0x01` → `00 09`) and Vial tap-dance (`0xFE 0x0D`) handlers.
3. **ChibiOS RTOS + AT32 HAL**:
   - Vector table `Initial SP = 0x20000400`, `_unhandled_exception` 2 bytes after `Reset_Handler` (`0x0801031D` / `0x0801031F`), tickless `TIM2` (IRQ 28), `SVCall` (`0x0801EC95`).
   - Strings `' main'` (`0x08022CFF`), `'idle'` (`0x08022D05`), `'DMA failure'` (`0x08022F4C`), and `at32_dma_streams` DMAMUX table (`0x08022E04`).
4. **EasyFlash v4.1.0 (MIT License)**:
   - Strings `'EasyFlash V%s is initialize success.'`, `'4.1.0'`, `'You can get the latest version on https://github.com/armink/EasyFlash .'` (`0x08021B1A`–`0x08021CCE`).
   - HE configuration keys stored in EasyFlash (`0x0802211C`–`0x0802219F`): `ef_ar_cfg`, `ef_dks_cfg`, `ef_sta_cfg`, `ef_gdmc_cfg`, `ef_rs_socd_cfg` (plus `*_mg` magic keys).

### 3.3 GPL Compliance Status

- **QMK** and **`vial-qmk`** are licensed under **GNU GPLv2 (or later)**; ChibiOS is **GPLv3 / Apache-2.0**; EasyFlash is **MIT**.
- Distributing compiled `vial-qmk` binaries (pre-flashed on keyboards and hosted on `cdn.atk.pro` / `bpcdn.atkgear.com`) without corresponding complete source code is a **GPLv2 license violation**.
- Searches across GitHub, Gitee, `qmk/qmk_firmware`, and `vial-kb/vial-qmk` found **zero** published source repositories from Shenzhen Yizhita, MADLIONS/FGG, ATK, or VGN. Neither Yizhita nor MADLIONS currently appears in [`qmk/qmk_firmware/docs/license_violations.md`](https://github.com/qmk/qmk_firmware/blob/master/docs/license_violations.md).

### 3.4 Community Reverse-Engineering Projects, Drivers & Open Firmwares

| Project | URL | Target / Scope | Relevance to MAD60 HE V2 (`373B:1122`) |
|---|---|---|---|
| **Project Unmad** (`unmad-firmware`, `unmad-bootloader`, `unmad-configurator`) | [github.com/thienanbeou/unmad-firmware](https://github.com/thienanbeou/unmad-firmware) · [unmad-bootloader](https://github.com/thienanbeou/unmad-bootloader) | `libhmk` + `hmkconf` port + open sector-0 bootloader for **MAD60 HE V1 (`373B:105D`, APM32F405)** | **Do NOT flash on V2!** Invaluable reference for container format (`fwtool.py`), vendor bootloader protocol, and EasyFlash/QMK analysis. |
| **ZHEK** | [github.com/JiapengLi/zhek](https://github.com/JiapengLi/zhek) | Bare-metal CherryUSB + HOMA 8 kHz HE firmware for **MAD60 HE V1 (`373B:1054`, APM32F407/405)** | **Do NOT flash on V2!** Documents custom Madlions MCU laser marking, HOMA DMA scan technique, and `mad60cli.py`. |
| **`peppapighs/libhmk` + `hmkconf`** | [github.com/peppapighs/libhmk](https://github.com/peppapighs/libhmk) · [hmkconf](https://github.com/peppapighs/hmkconf) | Open-source HE keyboard firmware (GPLv3) | **Directly applicable!** Already includes full **`at32f405xx` HAL**, `linker/at32f405xc.ld`, `OTGHS` support, and `keyboards/he60-v2` (AT32F405RCT7). |
| **QMK AT32F402/AT32F405 PR** | [github.com/qmk/qmk_firmware/pull/25215](https://github.com/qmk/qmk_firmware/pull/25215) | Open QMK PR adding Artery AT32F402/AT32F405 ChibiOS platform support | Useful if porting upstream QMK/Vial to AT32F405. |
| **ArteryTek Firmware Library & Community AT32 Tools** | [ArteryTek/AT32F402_405_Firmware_Library](https://github.com/ArteryTek/AT32F402_405_Firmware_Library) · [koendv/at32f405-uf2boot](https://github.com/koendv/at32f405-uf2boot) | Official Artery SDK headers/drivers; UF2 bootloader for AT32F405 | Reference for CRM PLL, OTGHS PHY, flash controller, and ROM bootloader. |
| **OpenMAD** | [github.com/acciaw/OpenMAD](https://github.com/acciaw/OpenMAD) | Python local userspace configurator for `DuckBread` (`0x373B`) boards | Documents 25-board `DuckBread` registry (`devices.py`) and HID protocol. |
| **MAD68 HE Studio** | [github.com/m3lonxd/mad68-linux](https://github.com/m3lonxd/mad68-linux) | Rust/egui cross-platform userspace configurator for `0x373B` boards | Reference for cross-platform HID transport & `DuckBread` features. |
| **MADLIONS 60 Configurator** | [github.com/MemoryHazy313/madlions-configurator](https://github.com/MemoryHazy313/madlions-configurator) | Windows Python/WebView2 lighting & HE configurator (`373B:1054`) | Userspace HID reference only (no flashing). |
| **Mad60heV2Turkce / SignalRGB Plugins** | [CanFlexJS/Mad60heV2Turkce](https://github.com/CanFlexJS/Mad60heV2Turkce) · [Phoenix6640/MAD60HE-SignalRGB-Support](https://github.com/Phoenix6640/MAD60HE-SignalRGB-Support) | Localized driver repack / SignalRGB HID plugins | Community RGB references. |

---

## 4. Artery AT32F405xC Datasheet, Flash Map & SWD / DFU Recovery Notes

### 4.1 Key AT32F405xC Hardware Specifications

Source: [Artery AT32F405 Product Page](https://www.arterychip.com/en/product/AT32F405.jsp) & [`ArteryTek/AT32F402_405_Firmware_Library`](https://github.com/ArteryTek/AT32F402_405_Firmware_Library)

- **Core**: 32-bit ARM Cortex-M4F (DSP + single-precision FPU), up to **216 MHz** (requires 6 flash wait states and 1.3 V internal LDO via `PWC`).
- **Flash**: **256 KB** main Flash (`AT32F405xC`, `0x08000000`–`0x0803FFFF`), **2 KB (`0x800`) uniform sector erase** (128 sectors total), plus **20 KB System Memory** (`0x1FFFA400`–`0x1FFFF3FF`).
- **SRAM**: **96 KB** default (`0x20000000`–`0x20017FFF`, first 48 KB with parity option) + 6 KB configurable SRAM extension (up to 102 KB).
- **USB**: Dual OTG controllers — **`OTGFS1`** (`0x50000000`, `PA11`/`PA12`, embedded FS PHY with crystal-less device mode) **and `OTGHS`** (`0x40040000`, `PB14`/`PB15`, **embedded USB 2.0 High-Speed 480 Mbit/s PHY** with 4 KB dedicated FIFO, requires 12 MHz HEXT clock).
- **ADC**: 1 × 12-bit, 2 MSPS SAR `ADC1` (`0x40012000`, up to 16 external channels on 64-pin package).
- **DMA**: `DMA1` (7 channels) + `DMA2` (7 channels) with flexible **DMAMUX** (`0x40026100` / `0x40026500`).
- **System Info Registers**: Flash size in KB at `0x1FFFF7E0`; 96-bit Unique ID at `0x1FFFF7E8`.

### 4.2 Confirmed MAD60 HE V2 Flash & RAM Map

| Region | Address Range | Size | Contents & Evidence |
|---|---|---|---|
| **Vendor Bootloader** | `0x08000000` – `0x08007FFF` | 32 KB (16 × 2 KB) | Stock USB HID bootloader (`373B:210B` or `373B:210D`, usage page `0xFF`, usage `0x01`). App jumps to `0x08000004` (`0x08016E24`). |
| **EasyFlash Settings** | `0x08008000` – `0x0800FFFF` | 32 KB (16 × 2 KB) | EasyFlash v4.1.0 KV store (`ef_ar_cfg`, `ef_dks_cfg`, `ef_sta_cfg`, `ef_gdmc_cfg`, `ef_rs_socd_cfg`). Confirmed start `0x08008000` (`0x08014744`). |
| **Application Firmware** | `0x08010000` – `0x0803FFFF` | 192 KB (96 × 2 KB) | `MAD60HEV2_Ultra_V101.bin` loads at `0x08010000` (`78,724` bytes → `0x08023384`; ~113 KB free space). |
| **System Memory (BootROM)** | `0x1FFFA400` – `0x1FFFF3FF` | 20 KB | Artery factory ROM bootloader (USB DFU + USART ISP). App contains an explicit jump routine to `0x1FFFA400`/`0x1FFFA404` (`0x08016E90`). |
| **Main SRAM** | `0x20000000` – `0x20017FFB` | ~96 KB | ChibiOS main stack (`0x20000400`), BSS/data, runtime buffers. |
| **Bootloader RAM Mailbox** | `0x20017FFC` – `0x20017FFF` | 4 bytes | Survives soft reset; firmware writes **`0x96969696`** here before jumping to `0x08000004` (`0x08016D8C`, `0x08016E24`). |

### 4.3 ROM USB DFU vs. Vendor Bootloader vs. SWD Recovery

1. **Huge Recovery Advantage over V1 — Native AT32F405 ROM USB DFU on `OTGHS`**:
   - On MAD60 HE V1 (Geehy APM32F405), the factory ROM DFU only drove `OTG_FS` (`PA11`/`PA12`), which were wired as matrix columns, making ROM DFU completely unreachable over USB.
   - On **AT32F405**, Artery's 20 KB System Memory bootloader (`0x1FFFA400`) supports **USB DFU on BOTH `OTGFS1` (`PA11`/`PA12`) AND `OTGHS1` (`PB14`/`PB15`)**, provided the board has a **12 MHz HEXT crystal** (standard for AT32F405 `OTGHS`).
   - Entering ROM DFU: either pull **`BOOT0` HIGH** during power-on/reset, or invoke the firmware's `0x1FFFA400` jump (likely via VIA `0x0B` `id_bootloader_jump`, though **do not test `0x0B` before SWD/DFU verification**). In ROM DFU mode, Artery chips enumerate as USB VID **`2E3C`**, PID **`DF11`** (flashable with **Artery ICP/ISP Programmer** or `dfu-util` with Artery DFU support).
2. **SWD Hardware Debug & Backup (Required Before Any Flashing)**:
   - **Pins**: `PA13` (`SWDIO`), `PA14` (`SWCLK`), `NRST`, `GND`, `3V3` (`VTREF`).
   - **Recommended Debug Probes**:
     - **Artery AT-Link** (official, zero-friction with Artery ICP Programmer & OpenOCD).
     - **CMSIS-DAP** (DAPLink / Raspberry Pi Pico `debugprobe`) — works with Artery ICP, pyOCD, and Artery OpenOCD.
     - **ST-Link V2/V3** or **Segger J-Link** — works over standard ARM SWD with pyOCD (`--pack`), Artery OpenOCD, or J-Link Commander (Artery provides J-Link device support patches).
     - *Avoid WCH-Link* unless explicitly switched to ARM DAP-Link mode.
   - **Software Tooling for AT32F405**:
     - **Artery ICP Programmer** (Windows, official from `arterychip.com`): best first tool to inspect **FAP (Flash Access Protection)** / option bytes and dump the full 256 KB (`0x08000000`–`0x0803FFFF`) including the irreplaceable vendor sector-0 bootloader (`0x08000000`–`0x08007FFF`).
     - **pyOCD**: Install Artery's official CMSIS-Pack (`ArteryTek.AT32F402_405_DFP.*.pack`) and invoke `pyocd ... --pack ArteryTek.AT32F402_405_DFP.*.pack -t at32f405rct7`.
     - **OpenOCD**: Requires Artery's OpenOCD build/patches (`at32f405` flash driver with 2 KB sectors); stock upstream `stm32f4x.cfg` will **not** erase/program AT32F405 flash correctly.
     - **`probe-rs`**: Check target support via `probe-rs chip list | findstr -i at32f405`; if absent, generate a custom target YAML from Artery's CMSIS-Pack with `target-gen`.
3. **Critical Pre-Flash Safety Rules**:
   - **Check FAP (readout protection) first** over SWD. If FAP is disabled (Level 0, like V1), immediately dump the full 256 KB flash (`0x08000000`–`0x0803FFFF`) and save the sector-0 bootloader (`0x08000000`–`0x08007FFF`) — the vendor never publishes the bootloader binary!
   - If FAP is enabled (Level 1), **do not** unlock/clear FAP unless you are willing to permanently lose the vendor sector-0 bootloader (clearing FAP triggers a full-chip mass erase; you would then need an open replacement bootloader or rely on AT32F405 ROM DFU / `0x08000000`-linked firmware).
   - Before trusting software bootloader recovery, confirm which bootloader PID (`373B:210B` vs. `373B:210D`) the board actually enumerates as and whether the stock bootloader requires a specific protocol for Yateli (2 KB page erase vs. 128 KB sector erase).

---

## 5. PCB Photo Checklist (If Owner Opens the Case)

If you disassemble the MAD60 HE V2 to complete hardware verification, photograph these **10 specific targets** with sharp macro lighting (angled light helps read laser-etched IC markings):

1. **Full PCB front & back overview** — board revision silkscreen (e.g. `MAD60_V2_...`, date code, ODM code) and overall layout.
2. **Main MCU close-up** — exact top laser marking (even if custom Madlions-marked) and **clear view of pin count on one side** (16 pins/side = LQFP64/QFN64 → `AT32F405RCT7`/`RCU7`).
3. **Crystal oscillator(s) next to the MCU** — read frequency marking (expecting **`12.000` MHz** for AT32F405 `OTGHS` PHY & ROM DFU).
4. **Analog multiplexers (cluster of 16-pin / 24-pin ICs near the MCU / switch grid)** — count how many chips are fitted and read the exact IC silkscreen (e.g. `4051`, `2251`, `4851`, `1551`).
5. **Single Hall-effect sensor close-up (under any key position)** — SOT-23 / DFN-3 package orientation and 3–4 character SMD top marking.
6. **RGB LED close-up + any LED power MOSFET / buffer IC** — confirm 4-pin addressable LED package and trace `PC9`/`PC8` if visible.
7. **Debug & recovery pads (underside of PCB)** — look for unpopulated 4–5 pin headers or gold test pads labeled `SWDIO` / `DIO`, `SWCLK` / `CLK`, `NRST` / `RST`, `GND`, `3V3`, **`BOOT0` / `BOOT`**, and any `TX`/`RX` UART pads.
8. **USB-C receptacle area** — verify whether `D+`/`D-` route directly to MCU `PB14`/`PB15` (confirming no external ULPI PHY) and capture the USB ESD diode marking (typically 6-pin SOT-23-6 near the USB-C port).
9. **Power regulation section** — 5 V → 3.3 V LDO/buck IC(s) and any dedicated analog/Hall sensor `AVDD` regulator markings.
10. **Any secondary IC or SPI flash chip** — confirm whether an external SPI/QSPI flash chip is populated or unpopulated (8-pin SOIC/WSON footprint).
