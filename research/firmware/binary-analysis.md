# MADLIONS MAD60 HE V2 Ultra (v1.01) — Static Firmware Binary Analysis

Static reverse engineering of the official stock firmware binary for the **MADLIONS MAD60 HE V2 Ultra** (`373B:1122`, bootloader `373B:210D`, firmware v1.01). All analysis was performed strictly offline on the unpacked ARM Cortex-M4F payload (`app_0x08010000.bin`); no physical hardware was touched.

---

## 1. Executive Summary & Key Discoveries

1. **Exact MCU Identified: Artery `AT32F405xC`** (ARM Cortex-M4F with FPv4-SP FPU, **256 KB Flash** at `0x08000000..0x0803FFFF` in 128 × 2 KB pages, **96 KB SRAM** at `0x20000000..0x20017FFF`, native USB 2.0 High-Speed PHY at `OTGHS1 = 0x40040000`, `OTGHS_IRQn = 77`, running at **196 MHz** from a 12 MHz HEXT crystal).
2. **Real QMK + Vial + ChibiOS + EasyFlash V4.1.0 (GCC `arm-none-eabi-gcc` + newlib):**
   - Decisively **not** a clean-room proprietary stack: contains ChibiOS `crt0_v7m.S`, ChibiOS RTOS (`main`/`idle` threads, `SVCall` context switch, `DMA failure`), QMK `eeconfig` (`0xFEE6`) + embedded-flash wear-leveling, Vial protocol v6 (`0xFE 0x00..0x0D`, UID `A2 6F C3 2B 5D 9E 6D 7D`, LZMA-compressed 807-byte `vialrgb` keyboard definition at `0x0802276A`), and MIT-licensed EasyFlash V4.1.0.
3. **256 KB Flash Layout (Surprise: EasyFlash Sits Inside the First 64 KB!):**
   - `0x08000000 .. 0x08007FFF` (**32 KB**, pages 0–15): DuckBread IAP bootloader (`373B:210D`).
   - `0x08008000 .. 0x0800FFFF` (**32 KB**, pages 16–31): **EasyFlash V4.1.0 ENV partition** (16 × 2 KB log-structured sectors storing Hall-Effect calibration, actuation/RT/deadzone, switch types, DKS, SOCD/RS, and custom per-key RGB).
   - `0x08010000 .. 0x0803BFFF` (**176 KB**, pages 32–119): Application slot (stock v1.01 uses `78,724` bytes = 39 pages `0x08010000..0x080237FF`).
   - `0x0803C000 .. 0x0803FFFF` (**16 KB**, pages 120–127): **QMK wear-leveling EEPROM backing store** (8 KB logical EEPROM cached in SRAM at `0x200014D0..0x200034CF`, holding keymaps, 3091 B macros, 40 tap-dance slots, and `eeconfig_kb`).
4. **Hall-Effect Travel Curves Are Analytic Rational Functions (Not Lookup Tables):**
   - Every active switch type uses Cortex-M4F single-precision FPU math:
     $$y(x) = \left\lfloor \frac{A \cdot x}{x + B} + C \cdot x \right\rfloor \quad (\text{units of } 0.005\text{ mm}), \qquad \text{travel}_{0.01\text{mm}} = \min\!\left(T_{\max},\; \lfloor 0.5 + 0.5\,y \rfloor\right)$$
   - Six unique curves cover switch types `0..9` (`0/1/2/3/9` share the Magnetic Jade curve).
   - **CRITICAL FIRMWARE BUG (Types 10 & 11):** Switch types `10` (Hejin Low-Profile) and `11` (Gateron Low-Profile) are accepted by `SET 0x96 0x10`, **but their vtable slots `0x20001260[10..11]` are never initialized (remain `NULL` in `.bss`)**! Setting any key to type `10` or `11` causes `adc_to_travel` (`0x08015F6C`) to return `0` mm permanently (**dead key** until changed back!).
5. **Competitive Mode (`0x1E`) & False-Touch Prevention (`0x1D`) Findings:**
   - **Competitive mode (`sub 0x1E`) is never read by the scan or RT engine** — it is only stored in QMK EEPROM (`eeconfig_kb[4]`) and echoed to the web UI to unlock `0.01 mm` sliders.
   - Independently of `0x1E`, the firmware **unconditionally clamps RT press/release `< 0.02 mm` up to `0.02 mm` whenever `travel < 3.00 mm`**, and only permits `0.01 mm` RT steps at `travel >= 3.00 mm` (where magnetic flux gradient $dB/dz$ is steepest).
   - **False-touch prevention (`sub 0x1D`)** snaps any key with `travel > 3.34 mm` straight to `max_travel`.
6. **Bootloader Jump (`96 96 96 98`) Wipes All User Settings First!**
   - Before writing magic `0x96969696` to `0x20017FFC` (top 4 bytes of 96 KB SRAM) and jumping to `0x08000000`, the firmware calls `0x080164B0`, which **disables QMK EEPROM and erases all 5 EasyFlash keys** (calibration, actuation/RT, switch types, DKS, SOCD, custom LEDs).
   - An **undocumented Artery ROM DFU jump (`96 96 96 96`)** jumps directly to AT32F405 internal System Memory DFU at `0x1FFFA400`!

---

## 2. Firmware Acquisition, Verification & Unpacking

Both official download sources for MAD60 HE V2 Ultra (`373B:1122` / boot `373B:210D`, `firmwareMark: "mad60"`) were downloaded offline and confirmed **100% byte-for-byte identical**. No other official versions for `373B:210D` / `mad60` exist in `firmware-api-response.json` or `firmwareFgg-atk.json` (only v1.01).

| Artifact | Path | Size (bytes) | SHA-256 |
|---|---|---:|---|
| Primary (`bpcdn.atkgear.com`) == Mirror (`cdn.atk.pro`) | `stock/MAD60HE_V2_Ultra_V101_stock.bin` | `78,742` (`0x13396`) | `6e7a8ddb4cdfa0798d9ad3060fd60337cdb41596906e187705d4a49b25d5c6ea` |
| Extracted raw ARM image (`0x08010000`) | `stock/app_0x08010000.bin` | `78,724` (`0x13384`) | `c669372312be6ebb2d1f3fd27292e123a4683d4e5f6470582f3c295cf6430d2d` |

Unpacked and verified via `parse_upgrade.py`:
- Header (`0x00..0x0D`): `37 3B 11 22  37 3B 21 0D  01 01  00 01 33 84` (`373B:1122`, boot `373B:210D`, `v1.01`, `78,724` B payload = 39 × 2 KB pages).
- Trailing checksum (`0x13392..0x13395`): `0x54DA063E` == `(0x55555555 - sum(payload)) & 0xFFFFFFFF` (**PASS**).
- Unencrypted, unsigned raw ARM binary.

---

## 3. MCU Identification, Vector Table, Startup & Toolchain

### 3.1 Exact MCU Proof: Artery `AT32F405xC`

| Evidence | Value in Binary | What It Pinpoints |
|---|---|---|
| Vector table length | 128 words (`0x000..0x1FC`: 16 core + 112 IRQs) | Cortex-M4 with extended NVIC |
| `IRQ11..17`, `IRQ56..60`, **`IRQ68..69`** | DMA1 Ch1–7, DMA2 Ch1–5, **DMA2 Ch6–7** | Artery AT32F402/405 (`DMA2_Channel6_IRQn = 68`, `DMA2_Channel7_IRQn = 69`) |
| **`IRQ77`** (`0x08020F41`) | **`OTGHS_IRQn = 77`** | **AT32F405** specifically (AT32F402 lacks USB HS PHY; only AT32F405 has `OTGHS` at IRQ 77 & `0x40040000`) |
| `DMA1`/`DMA2` DMAMUX registers | `0x40026104..0x4002611C`, `0x40026504..0x4002651C` | Artery AT32F402/405 DMAMUX layout (`DMA_BASE + 0x104`) |
| Bootloader RAM magic address (`0x08016DC6`) | `0x20017FFC` (`0x20018000 - 4`) | **96 KB SRAM** (`0x20000000..0x20017FFF`, AT32F405 default SRAM size) |
| ChibiOS EFL descriptor (`0x08022DE8`) | Base `0x08000000`, `128` sectors × `0x0800` (2 KB) = `0x40000` | **256 KB Flash** (`AT32F405xC` — `'C'` = 256 KB; app ends at `0x08023384 > 128 KB`) |
| ROM DFU jump address (`0x08016E7E`) | `0x1FFFA400` | Artery AT32F402/405 System Memory bootloader base |
| `SCB->CPACR` (`0x0801022E`) + VFP instructions | `0x00F00000` (CP10/CP11 full access), `vldr`/`vmul.f32`/`vfma.f32` | ARM Cortex-M4F (FPv4-SP hardware single-precision FPU) |

### 3.2 Vector Table (`0x08010000 .. 0x080101FF`)

All unused vectors point to the default infinite-loop stub `0x0801031F` (`0x0801031E: bl 0x08010322; b .`). Active entries:

| Vector | Offset | Handler (Thumb) | Peripheral / Function |
|---|---:|---|---|
| Initial SP | `+0x000` | `0x20000400` | Main Stack Pointer top (1 KB MSP: `0x20000000..0x200003FF`) |
| `Reset_Handler` | `+0x004` | `0x0801031D` | Branches directly to ChibiOS `_crt0_entry` at `0x08010200` |
| `SVCall` | `+0x02C` | `0x0801EC95` | ChibiOS RTOS context switch (`_port_switch` / `SVCall`) |
| `IRQ6..10` | `+0x058..0x068` | `0x0801FF05..0x0801FFA5` | `EXINT0..EXINT4` (ChibiOS PAL line callbacks) |
| `IRQ11..17` | `+0x06C..0x084` | `0x080205CD..0x08020645` | `DMA1_Channel1..7` (ChibiOS DMA ISR dispatch) |
| `IRQ18` | `+0x088` | `0x080214CD` | `ADC1` |
| `IRQ23` | `+0x09C` | `0x0801FFCD` | `EXINT9_5` |
| `IRQ28` | `+0x0B0` | `0x080200A1` | `TMR2` (GPT trigger for 32 kHz ADC Hall scan) |
| `IRQ29` | `+0x0B4` | `0x080200B5` | `TMR3` (ChibiOS system tick / ST driver) |
| `IRQ40` | `+0x0E0` | `0x08020031` | `EXINT15_10` |
| `IRQ56..60` | `+0x120..0x130` | `0x08020659..0x080206A9` | `DMA2_Channel1..5` |
| `IRQ68..69` | `+0x150..0x154` | `0x080206BD..0x080206D1` | `DMA2_Channel6..7` |
| `IRQ77` | `+0x174` | `0x08020F41` | **`OTGHS1`** (USB 2.0 High-Speed 480 Mbps OTG ISR) |

### 3.3 Startup, Memory Scatter Map & Compiler Fingerprint

- **Toolchain:** GNU `arm-none-eabi-gcc` + `newlib` (`../../../../../../../../newlib/libc/stdlib/rand.c` at `0x08022F70`), `-Os` / `-O2` with hardware FPU (`-mcpu=cortex-m4 -mfpu=fpv4-sp-d16 -mfloat-abi=hard`), linked against ChibiOS `crt0_v7m.S`.
- **Startup sequence (`0x08010200`):**
  1. `cpsid i`; sets `MSP = 0x20000400`, `PSP = 0x20000C00`, `SCB->VTOR = 0x08010000`.
  2. Enables FPU (`FPCCR = 0xC0000000`, `CPACR = 0x00F00000`, `FPSCR = 0`, `FPDSCR = 0`, `CONTROL = 0x06` = PSP + FPCA).
  3. Calls `__early_init` (`0x0801E540`) and `boardInit` (`0x0801E09C` -> `0x0801FA5C` -> `0x0801FDE0` clock init).
  4. Fills MSP (`0x20000000..0x20000400`, 1 KB) and PSP (`0x20000400..0x20000C00`, 2 KB) with ChibiOS `CRT0_STACKS_FILL_PATTERN = 0x55555555`.
  5. Copies `.data` from flash **`0x08023028..0x08023384`** (`860` bytes, `0x35C`) into SRAM **`0x20000C00..0x20000F5C`**.
  6. Zeroes `.bss` in SRAM **`0x20000F60..0x20006A8C`** (`23,340` bytes, `0x5B2C`).
  7. Calls `main()` at **`0x08019086`** (total static SRAM footprint: `27,276` bytes out of `98,304` bytes = **27.7% of 96 KB SRAM**).

### 3.4 Clock Configuration (`0x0801FDE0`, `CRM = 0x40023800`)

- `FLASH->PSR` (`0x40023C00`) = `0x0156` (6 wait states + flash prefetch/branch cache).
- `PWC->LDOOV` (`0x40007010`) = `0x03` (1.3 V core LDO for high-speed operation).
- Enables `HEXT` (12 MHz external crystal required by AT32F405 internal USB HS PHY).
- Writes `CRM->PLLCFG` (`0x40023804`) = **`0x40523103`**:
  - `PLL_RCS = 1` (HEXT = 12 MHz), `PLL_MS = 3` (ref = 4 MHz), `PLL_NS = 196` (VCO = 784 MHz), `PLL_FP = 2` (`/4`), `PLLU_EN = 1`.
  - **System Clock `SCLK = 784 MHz / 4 = 196 MHz`** (independently cross-checked by the DWT cycle-counter delay loop at `0x08016B76`: `1000 × 58,800` cycles = `58,800,000` cycles = `300 ms` at `196,000` cycles/ms).

---

## 4. Peripheral & Hardware Register Map

| Peripheral | Base Address | Usage in Firmware |
|---|---|---|
| `TMR2` | `0x40000000` | ChibiOS GPT (`0x080219C0`, freq `320,000 Hz`, period `10` -> **`32 kHz`** ADC trigger rate = **`4 kHz`** full 8-mux board scan!) |
| `TMR3` | `0x40000400` | ChibiOS RTOS system timer (`IRQ29`) |
| `SPI3` | `0x40003C00` | RGB LED matrix driver bus (`PC10` SCK, `PC11` MISO, `PC12` MOSI, AF6) |
| `PWC` | `0x40007000` | Core LDO voltage scaling (`LDOOV = 3` at `+0x10`) |
| `ADC1` | `0x40012000` | 12-channel circular DMA Hall-effect & rail-monitor ADC (`ADC1->ODT = 0x4001204C`, common `0x40012300`) |
| `EXINT` | `0x40013C00` | External interrupts (`IRQ6..10, 23, 40`) |
| `GPIOA` | `0x40020000` | 7 Hall ADC inputs: `PA0, PA1, PA2, PA3, PA5, PA6, PA7` |
| `GPIOB` | `0x40020400` | 1 Hall ADC input (`PB1`) + **3 analog mux select lines (`PB3, PB4, PB5`)** |
| `GPIOC` | `0x40020800` | 1 Hall ADC input (`PC5`), **RGB driver CS (`PC8`) & EN (`PC9`)**, **SPI3 (`PC10, PC11, PC12`)** |
| `GPIOD` / `GPIOF` | `0x40020C00` / `0x40021400` | Board GPIO init |
| `CRM` | `0x40023800` | PLL / clock gating / peripheral reset (`0x08016DA0`, `0x0801FDE0`) |
| `FLASH` | `0x40023C00` | Internal flash unlock (`0x45670123` / `0xCDEF89AB`), 2 KB page erase & program (`0x08020140`) |
| `DMA1` + `DMAMUX` | `0x40026000` (`+0x104..0x11C`) | ADC1 & SPI3 DMA channels (`IRQ11..17`) |
| `DMA2` + `DMAMUX` | `0x40026400` (`+0x104..0x11C`) | DMA2 channels 1–7 (`IRQ56..60, 68..69`) |
| **`OTGHS1`** | **`0x40040000`** | **USB 2.0 High-Speed (480 Mbps) OTG controller (`IRQ77`)** |

### 4.1 RGB LED Hardware (`AW20216S`)
- Driver vtable at `0x08022640` (`init = 0x0801B999`, `set_color = 0x0801B9B5`, `set_all = 0x0801BA15`, `flush = 0x0801BA61`).
- Drives a single **Awinic `AW20216S`** 216-channel (18×12) SPI RGB matrix controller on **SPI3** (`PC10/11/12`), with Chip Select on **`PC8`** and Hardware Enable on **`PC9`**.
- Init (`0x0801B906`) configures Global Current Control (`Page 0 reg 0x01 = 0xC8 = 200`), 18 current-scaling regs (`Page 4 reg 0x00..0x11 = 0xC8`), and flushes a **216-byte (`0xD8`)** PWM frame buffer (`0x20006645`) to `Page 2 reg 0x00` for **63 LEDs** (mapping table at `0x080221A1`, 4 bytes/LED `[chip, r_idx, g_idx, b_idx]`).

### 4.2 Analog Mux & Hall Sensor Wiring (`0x080219D0` & `0x080219F4`)
- **9 analog muxes (8:1, e.g., 74HC4051)** share 3 select lines **`PB3` (bit 0), `PB4` (bit 1), `PB5` (bit 2)**, feeding **9 ADC1 channels** (`ch[0..8]` = `PB1, PC5, PA0, PA1, PA2, PA3, PA5, PA6, PA7`), plus **3 voltage/rail monitor channels** (ADC group `num_channels = 12`, circular DMA buffer `0x20005834`, rail readings copied to `0x20003E4C[0..2]`).
- Exact `8 mux × 9 ADC ch` matrix lookup table at `0x080219F4` (61 real keys + 11 unused `[FF,xx]` slots):

| Mux (`PB5:PB3`) | ch0 (`PB1`) | ch1 (`PC5`) | ch2 (`PA0`) | ch3 (`PA1`) | ch4 (`PA2`) | ch5 (`PA3`) | ch6 (`PA5`) | ch7 (`PA6`) | ch8 (`PA7`) |
|---:|---|---|---|---|---|---|---|---|---|
| 0 | — | (2,1) | (2,3) | (2,5) | — | (2,8) | (2,10) | (3,12) | (4,11) |
| 1 | (0,0) | (1,1) | (1,3) | (1,5) | (0,7) | (1,8) | (1,10) | — | (4,12) |
| 2 | (1,0) | (0,1) | (0,3) | (0,5) | (1,7) | (0,8) | (0,10) | — | — |
| 3 | (2,0) | (4,2) | (3,4) | (3,6) | (4,6) | (3,9) | (3,11) | (4,10) | (3,13) |
| 4 | (3,1) | (1,2) | (1,4) | (1,6) | — | (1,9) | (1,11) | (1,12) | — |
| 5 | — | (2,2) | (2,4) | (2,6) | (3,8) | (2,9) | (4,9) | — | (2,13) |
| 6 | (4,0) | (0,2) | (0,4) | (0,6) | — | (0,9) | (0,11) | (0,12) | (1,13) |
| 7 | (4,1) | (3,3) | (3,5) | (3,7) | (2,7) | (3,10) | (2,11) | — | (0,13) |

---

## 5. QMK / VIA / Vial Lineage Check

**Verdict: 100% real QMK Firmware + Vial + ChibiOS + EasyFlash V4.1.0** (not a custom/clean-room VIA clone).

Conclusive artifacts inside `app_0x08010000.bin`:
- **ChibiOS RTOS:** `crt0_v7m.S` stack fill (`0x55555555`), thread names `" main"` / `"idle"` (`0x08022CFF`), `"DMA failure"` (`0x08022F4C`), `SVCall` context switch (`0x0801EC95`), ChibiOS EFL/GPT/ADC/SPI/USB drivers.
- **QMK Core:** Standard `EECONFIG_MAGIC_NUMBER = 0xFEE6` (`0x08018810`), QMK wear-leveling embedded flash driver (`0x08019820..0x08019E40`), `eeconfig_kb` (`0x200065EA`, 5 bytes), standard `raw_hid_receive` VIA protocol v9 dispatcher (`0x0801D364`).
- **Vial (v6):** Full `0xFE` dispatcher (`0x0801BB60`) returning Vial protocol `6`, 8-byte Vial keyboard UID **`A2 6F C3 2B 5D 9E 6D 7D`** (`0x08022750`), 40 tap-dance slots (`on_dance_finished_tgl`, `on_dance_reset_tgl`, `on_dance_tgl` at `0x08022309`), and an **LZMA/XZ-compressed Vial keyboard definition** at `0x0802276A` (324 bytes compressed -> 807 bytes JSON: `{"matrix":{"rows":5,"cols":14},"lighting":"vialrgb","layouts":{"keymap":[...]}}`).
- **EasyFlash V4.1.0:** Exact upstream banner `"EasyFlash V4.1.0"` & `"https://github.com/armink/EasyFlash"` at `0x08021B14..0x08021BA5`.
- **Licensing note:** QMK Firmware and Vial are licensed under **GPLv2+**, and ChibiOS (community) under **GPLv3**. Distributing compiled firmware binaries without offering corresponding source code triggers GPL source-distribution obligations.

---

## 6. USB & HID Descriptors

Extracted directly from `0x08022A20 .. 0x08022C47`:

- **Device Descriptor (`0x08022A96`, 18 B):** `bcdUSB = 0x0200` (USB 2.0 HS), `bMaxPacketSize0 = 64`, **`idVendor = 0x373B`**, **`idProduct = 0x1122`**, `bcdDevice = 0x0001`, `bNumConfigurations = 1`.
- **Device Qualifier (`0x08022AA8`, 10 B):** `0A 06 00 02 00 00 00 40 01 00` (confirms dual HS/FS capability).
- **String Descriptors:**
  - `0` (`0x08022AF6`): LangID `0x0409` (en-US)
  - `1` Manufacturer (`0x08022AFA`): `"Shenzhen Yizhita Technology Co., Ltd"`
  - `2` Product (`0x08022B46`): `"MAD60 HE V2"`
  - `3` Serial (`0x08022B82`): `"MAD HE"`
- **Configuration Descriptor (`0x08022A3B`, 91 B):** `bmAttributes = 0xA0` (Bus-powered + Remote Wakeup), `bMaxPower = 500 mA`, **3 HID interfaces**, all endpoints configured with **`bInterval = 1`** (on USB 2.0 High-Speed: $2^{1-1} \times 125\,\mu\text{s} = 125\,\mu\text{s} \implies$ **8,000 Hz** polling!):

| Interface | Class / Sub / Proto | Endpoints (MaxPkt, `bInterval`) | HID Report Desc Addr & Len | Contents |
|---:|---|---|---|---|
| **0** | HID Boot Keyboard (`03/01/01`) | `0x81` IN (8 B, `1`) | `0x08022AB2` (`68` B) | Standard 6KRO boot keyboard (8 modifier bits, 1 reserved, 6 keycodes, 5 LED out bits) |
| **1** | **Raw HID (`03/00/00`)** | `0x82` IN (32 B, `1`), `0x03` OUT (32 B, `1`) | `0x08022B60` (`34` B) | **Usage Page `0xFF60`, Usage `0x61`**, 32-byte Input (`0x62`) + 32-byte Output (`0x63`) |
| **2** | Shared HID (`03/00/00`) | `0x84` IN (32 B, `1`) | `0x08022B92` (`182` B) | Report ID `2` = 8-button mouse + X/Y/V/H wheel; ID `3` = System Control (`0x01..0xB7`); ID `4` = Consumer Control (`0x01..0x02A0`); ID `7` = **NKRO Keyboard** (8 modifier bits + 240-bit key bitmap `0x00..0xEF` + 5 LEDs) |

---

## 7. Command Dispatchers (`raw_hid_receive`, VIA, Vial, Vendor `0x96`, IAP `0x98`)

Top-level `raw_hid_receive` is at **`0x0801D364`** (calls `raw_hid_send` at `0x0801E03C`).

### 7.1 VIA (`0x01..0x13`) & Vial (`0xFE`)
- **VIA (`0x0801D398` TBB jump table):**
  - `0x01` protocol version -> returns `0x0009` (VIA v9).
  - `0x02` get keyboard value: `0x01` uptime (ms), `0x02` layout options, `0x03` matrix state (only when Vial unlocked); any other `byte[1]` (including **`0x96`**!) falls through to **`via_command_kb` (`0x080164C0`)**.
  - `0x03` set keyboard value: `0x02` layout options; any other `byte[1]` (including **`0x96`**!) falls through to **`via_command_kb` (`0x080164C0`)**.
  - `0x04`/`0x05` get/set keycode, `0x06` keymap reset, `0x07`/`0x08`/`0x09` VIA/VialRGB lighting (`0x0801C13C`/`0x0801BF60`/`0x0801C244`), `0x0C` macro count (`16`), `0x0D` macro buffer size (`3091` B), `0x0E`/`0x0F` macro get/set, `0x10` macro reset, `0x11` layer count (`4`), `0x12`/`0x13` keymap buffer get/set.
  - **`0x0A` (EEPROM reset) and `0x0B` (bootloader jump)** both route to `0x080164C0` and return **NO-OP** (disabled in stock firmware).
- **Vial (`0xFE`, handler `0x0801BB60`):**
  - `0xFE 0x00` get keyboard ID (proto `6` + UID `A2 6F C3 2B 5D 9E 6D 7D` + `rgb=1`).
  - `0xFE 0x01` get definition size (`324` B); `0xFE 0x02` get definition chunk.
  - `0xFE 0x05/06/07/08` unlock status / start / poll / lock.
  - `0xFE 0x0D` dynamic entry: `0x00` counts (`40` tap dance, `0` combos, `0` key overrides), `0x01` get tap dance, `0x02` set tap dance.

### 7.2 Special `96 96 96 xx` Bootloader & Reset Commands (`0x080164C0`)

When `pkt[0..2] == 96 96 96`, **before inspecting `pkt[3]`**, the firmware **FIRST calls `0x080164B0` (which invalidates QMK EEPROM via `0x080187F4` and erases all 5 EasyFlash config keys via `0x080148CC`!) and sleeps 1000 ms**, then dispatches `pkt[3]`:

| Packet (`pkt[0..3]`) | Handler | Action |
|---|---|---|
| **`96 96 96 96`** *(UNDOCUMENTED)* | `0x08016E30` | Writes `0x96969696` to `0x20017FFC`, disables IRQs, resets all CRM peripherals + SysTick + NVIC, sets `CONTROL=0`, and **jumps directly to Artery AT32F405 internal System Memory USB DFU ROM at `0x1FFFA400`**! |
| **`96 96 96 97`** *(UNDOCUMENTED)* | `0x08016D84` + `0x080160F4` | Clears `0x20017FFC = 0x00000000` and triggers `NVIC_SystemReset()` (factory-reset + cold reboot into app). |
| **`96 96 96 98`** *(DuckBread IAP)* | `0x08016DC4` | Writes **`0x96969696`** to **`0x20017FFC`**, disables IRQs, resets all CRM peripherals (`0x08016DA0`) + `crm_reset` (`0x0801FDA0`) + SysTick + NVIC, loads `MSP = *(u32*)0x08000000`, and **jumps to `*(u32*)0x08000004`** (DuckBread IAP bootloader `373B:210D`). |

> **Safety Warning:** Because `0x080164D8` runs `0x080164B0` unconditionally on `96 96 96 xx`, entering bootloader mode via `96 96 96 98` (or DFU via `96 96 96 96`) **always wipes all settings and calibration** before jumping! Always take a full backup first.

### 7.3 Vendor `0x02 0x96 SS` (GET) & `0x03 0x96 SS` (SET) Complete Dispatch Table

Jump tables: **GET** at `0x0801652C` (`SS = 0x00..0x20`, caps at `0x20` — so `0x21` and `0x24` are NO-OPs!); **SET** at `0x080168E8` (`SS = 0x01..0x20`) plus special `03 96 96` (`0x08016862`).

| Sub (`SS`) | GET (`02 96 SS`) | SET (`03 96 SS`) | Notes / Undocumented Status |
|---:|---|---|---|
| `0x00` | `0x080165C4` — returns `01 01` (v1.01) at `pkt[5..6]` | *(N/A)* | HE firmware version |
| **`0x01`** | `0x080165CA` — get `cal_rest_adc[R,C]` (`u16be` @5) | `0x080169C4` — set `cal_rest_adc[R,C]` + save EF | **Undocumented in web driver! Direct per-key rest ADC read/write** |
| **`0x02`** | `0x080165E0` — get `cal_bottom_adc[R,C]` (`u16be` @5) | `0x080169C4` — set `cal_bottom_adc[R,C]` + save EF | **Undocumented! Direct per-key bottom ADC read/write** |
| `0x03` | `0x080165FA` — get `actuation[R,C]` (`u16be` @5) | `0x080169C4` — set `actuation[R,C]` + save EF | Single-key actuation |
| **`0x04`** | `0x08016606` — get `rt_on[R,C]` (`u8` @5) | `0x080169B0` — set `rt_on[R,C]` + save EF | **Undocumented single-field RT enable** |
| **`0x05`** | `0x08016618` — get `rt_release[R,C]` (`u16be` @5) | `0x080169C4` — set `rt_release[R,C]` + save EF | **Undocumented single-field RT release** |
| **`0x06`** | `0x08016632` — get `rt_press[R,C]` (`u16be` @5) | `0x080169C4` — set `rt_press[R,C]` + save EF | **Undocumented single-field RT press** |
| `0x07` | `0x0801664C` — get RT tuple `(on, rel, press)` @5..9 | `0x080169F2` — set RT tuple + save EF | Single-key RT |
| `0x08` | NO-OP | `0x08016A48` -> `0x08012F34` (legacy axle calibrate) | Re-seeds `rest_adc` from current live readings |
| **`0x09`** | `0x0801673C` — live ADC one key (`u16be` @5) | NO-OP | Implemented in firmware (unused by web UI) |
| **`0x0A`** | `0x08016760` — live travel one key (`u16be` @5) | NO-OP | Implemented in firmware (unused by web UI) |
| `0x0B` | `0x0801671E` — get deadzone `(top, bot)` @3..6 | `0x080169D8` — set deadzone + save EF | Top & bottom deadzone (0.01 mm) |
| **`0x0C`** | `0x08016684` — **full single-key dump** (`rest`, `bot`, `act`, `rt_on`, `rt_rel`, `rt_press` @5..15) | NO-OP | **Undocumented! Reads all 6 HE fields for `(R,C)` in 1 packet** |
| `0x0D` | `0x080166EE` — buffered actuation read (≤12 keys) | `0x08016A10` — buffered actuation write (≤11 keys) | Saves to EasyFlash only when `flash_op & 2` |
| `0x0E` | `0x08016706` — buffered RT read (≤4 keys) | `0x08016A2C` — buffered RT write (≤4 keys) | Saves to EasyFlash only when `flash_op & 2` |
| `0x0F` | `0x080167CE` — get DKS slot `0..19` (sub-field `1`) | `0x08016A4E` — set DKS slot `0..19` (sub-field `3`) | 20 slots × 16 B (`ef_dks_cfg`) |
| `0x10` | `0x080167FA` — sub-field `1` start session, `3` get one, `4` get buf (≤23) | `0x08016A7E` — sub-field `2` save+close, `5` set one, **`6` set buf (≤23, undocumented!)**, `7` set all | Sub-fields `5`/`7` require active session (`0x200011C7==1`) and allow `0..11`; **`6` bypasses session check** (clamps `>=12` to `4`) |
| `0x11` | `0x0801682E` — get `[rgbArea, wasd, mac, winLock, nkro]` | `0x08016ADC` — set feature block + save EEPROM | Writes `eeconfig_kb[0..2]` + `keymap_config` bits 4 & 7 |
| `0x12` | NO-OP | `0x080169AA` -> `0x08015394` | Saves custom per-key RGB (`ef_gdmc_cfg`, 189 B) |
| `0x13` | `0x080165BE` — get default layer byte | NO-OP | Active base layer |
| `0x14` | NO-OP (unsolicited TX only) | NO-OP | Unsolicited Fn-shortcut reports (`2`=WASD, `3`=Mac, `5`=NKRO) |
| `0x15` | NO-OP | `0x08016994` — factory reset (wipes EF+EEPROM, replies, sleeps 500 ms, reboots) | Full factory reset |
| **`0x16`** | `0x08016748` — live ADC buffer (≤12 keys, `u16be`) | NO-OP | Implemented in firmware (unused by web UI) |
| **`0x17`** | `0x08016766` — live travel buffer (≤12 keys, `u16be`) | NO-OP | Implemented in firmware (unused by web UI) |
| `0x18` | NO-OP | `0x08016988` -> `0x080153E4` | Calibration start |
| `0x19` | NO-OP | `0x0801698E` -> `0x080154F0` | Calibration finish & save to `ef_ar_cfg` |
| **`0x1A`** | `0x0801677E` — active-cal work flag one key (`u8` @5) | NO-OP | **Undocumented** (`cal_work_buf[R,C]` at `0x200063B0`) |
| **`0x1B`** | `0x08016786` — active-cal work flag buf (≤24 keys) | NO-OP | **Undocumented** |
| `0x1C` | `0x080167B6` — live `(adc, depth, cal_flag)` buf (≤4 keys) | NO-OP | Live calibration view |
| `0x1D` | `0x080165B8` — get `false_touch_prevention` (`eeconfig_kb[3]`) | `0x0801697A` — set + save EEPROM | Default `1` after reset (`0x080162B0`) |
| `0x1E` | `0x080165B0` — get `competitive_mode` (`eeconfig_kb[4]`) | `0x08016968` — set + save EEPROM | Stored in EEPROM only; never read by scan/RT engine |
| `0x1F` | `0x0801679E` — persisted calibrated flags (≤24 keys) | NO-OP | True when `cal_rest != 0xFFFF && cal_bot != 0xFFFF` |
| `0x20` | `0x080167E4` — get RS/SOCD slot `0..19` (sub-field `1`) | `0x08016A66` — set RS/SOCD slot `0..19` (sub-field `3`) | 20 slots × 11 B (`ef_rs_socd_cfg`) |
| **`0x96`** | *(N/A)* | **`0x08016862`** *(UNDOCUMENTED)* | **Factory QC / LED test mode:** `pkt[3]`=cycle RGB, `pkt[4..6]`=R/G/B; forces `rest=2100, bot=1200` on all keys; replies capability bytes `01 01 02 05 00 05 00 07 01 02 01 00` @7..18 |

---

## 8. Hall-Effect Pipeline & Switch-Type Travel Curves (Phase 7 Reference)

Complete machine-readable curve parameters and dense lookup arrays are exported in **`D:\Madlions\research\firmware\switch-curves.json`**.

### 8.1 End-to-End Signal Processing Pipeline (`0x08012FEC`, `matrix_scan`)

1. **Power-Rail Brownout Guard (`0x08012FF8..0x08013058`):**
   - Checks the 3 rail ADC channels (`0x20003E4C[0..2]`): requires `ch0 ∈ [1360..1550]`, `ch1 >= 2300`, `ch2 >= 2400`. If out of range (USB power sag), pauses scanning and blinks error indicator.
2. **ADC Capture & Filtering (`0x08012654` DMA ISR + `0x0801272C` filter):**
   - Circular 12-channel ADC1 DMA triggered at 32 kHz (advancing mux `0..7` on `PB3..PB5` each ISR -> **4 kHz full-board raw sample rate**).
   - Clamps raw ADC samples to `[0 (if <500) .. 3800]`, pushes into a per-sensor ring buffer (92-byte filter struct per mux×ch at `0x20003E54`), and averages valid samples (`[500..3800]`) while rejecting min/max outliers.
3. **Runtime Auto-Calibration Drift Tracking (`0x0801600C`, every 200 ms):**
   - If live `adc ∈ [1801..3799]` and (`rest[k] == 0` or `adc > rest[k] + 10`): raises RAM `rest[k]` (`0x200012F0`) to `adc`.
   - If live `adc ∈ [851..2199]` and (`bottom[k] == 0` or `adc + 10 < bottom[k]`): lowers RAM `bottom[k]` (`0x200011D4`) to `adc`.
   - *(Note: only updates live RAM `rest`/`bottom`, not flash.)*
4. **ADC-to-Travel Conversion (`0x08015F6C` -> `vtable[switch_type].adc_to_travel`):**
   - Noise floor at rest: `if (adc + 15 > rest) adc = rest; delta = rest - adc;`
   - Normalized swing `x`:
     - When calibrated (`rest != 0 && bottom != 0`): `span = (rest > bottom) ? (rest - bottom) : N`; `x = min(N, floor(0.5 + (N / span) * delta))`.
     - When uncalibrated: `x = min(N, floor(delta + 0.5))`.
   - Analytic rational + linear curve (in Cortex-M4F `float32`, except type 6 which uses integer `udiv` for the rational term):
     $$y = \left\lfloor \frac{A \cdot x}{x + B} + C \cdot x \right\rfloor, \qquad \text{travel}_{0.01\text{mm}} = \min\!\left(T_{\max},\; \lfloor 0.5 + 0.5\,y \rfloor\right)$$
5. **Bottom-Out Boost (`0x0801320E` -> `0x08015FC0`):**
   - If `travel > 330` (`3.30 mm`) and `0 <= (T_max - travel) <= 5` (`0.05 mm`): `travel = min(T_max, floor(travel * 1.007f))`.
6. **False-Touch Prevention (`0x08013220`, `sub 0x1D`):**
   - If enabled (`eeconfig_kb[3] != 0`) and `travel > 334` (`3.34 mm`): snaps `travel = T_max`.
7. **Deadzone Clamping (`0x08013474..0x08013560`, `sub 0x0B`):**
   - Top deadzone: if `dz_top != 0 && travel < dz_top` -> force **released**, reset RT state (`rt_state=0, peak=0, trough=0`).
   - Bottom deadzone: if `dz_bot != 0 && (T_max - travel) < dz_bot` -> force **pressed**, reset `rt_state=0`, pin RT peak & trough to `T_max - dz_bot`.
8. **Actuation & Rapid Trigger (`0x0801358C..0x08013728`):**
   - **Normal actuation (RT off):** Press when `travel >= actuation`; release when `travel + 4 < actuation` (**fixed `0.04 mm` release hysteresis**).
   - **Rapid Trigger (RT on):** Active once `travel > actuation`. Tracks rolling max (`peak` at `+0x04`) while pressed and rolling min (`trough` at `+0x06`) while released:
     - **Hard clamp below 3.00 mm:** When `travel < 300` (`3.00 mm`), effective `rt_press = max(rt_press, 2)` and `rt_release = max(rt_release, 2)` (`0.02 mm` floor). Only at `travel >= 3.00 mm` does `0.01 mm` take effect!
     - Releases when `peak - travel >= eff_rt_release`; re-presses when `travel - trough >= eff_rt_press`.
     - If `travel < actuation - 4` (`0.04 mm` below actuation): resets RT state to idle and releases key.
9. **Manual Calibration (`0x080153E4` / `0x0801545C` / `0x080154F0`):**
   - Tracks running max (`rest`) and min (`bottom`) per key in `cal_work_buf` (`0x200063B0`).
   - Marks key `done = 1` as soon as **`max_adc - min_adc > 500`** (`0x1F4`, `0x080154B4`).
   - On `0x19` finish, copies all `done` keys' `rest`/`bottom` into `ar_cfg`, writes `ef_ar_cfg` to EasyFlash, and reloads live RAM tables.

### 8.2 Switch-Type Travel Curves (`0x20001260`, initialized at `0x08015E0C`)

| Type ID | Switch Name (Web Driver) | Group | $T_{\max}$ (mm) | $N$ | $A$ | $B$ | $C$ | Clamp ADC | Eff. Max (Raw / Boost) | 10% ADC | 25% ADC | 50% ADC | 75% ADC |
|---:|---|---|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|---:|
| `0..3` | Magnetic Jade (`3` = 磁玉; `1` flips dir flag) | `jade` | `3.40` | `700` | `858.7900` | `292.1942` | `0.113086` | `986..2650` | `3.40 / 3.40` | `0.87` | `1.71` | `2.54` | `3.06` |
| **`4`** | **Magneto / Wanci (Factory Default)** | **`wanci`** | **`3.50`** | **`700`** | **`741.7924`** | **`174.3893`** | **`0.153907`** | **`1000..2700`** | **`3.50 / 3.50`** | **`1.12`** | **`1.99`** | **`2.74`** | **`3.19`** |
| `5` | Hejin Magnetic Amber (4.0 mm) | `amber` | `4.00` | `800` | `776.3340` | `179.1639` | `0.209364` | `1000..2700` | `4.00 / 4.00` | `1.28` | `2.26` | `3.10` | `3.62` |
| `6` | Hejin Magnetic Amber Pro | `amber_pro` | `3.50` | `800` | `759` *(int)* | `249` *(int)* | `0.151000` | `1000..2700` | `3.49 / 3.50` | `0.98` | `1.84` | `2.64` | `3.13` |
| `7` | TTC King of Magnetic Esports | `ttc` | `3.40` | `800` | `689.3506` | `243.4694` | `0.191809` | `1000..2650` | `3.40 / 3.40` | `0.93` | `1.75` | `2.53` | `3.03` |
| `8` | Huano Omega Magnetic | `huano` | `3.50` | `850` | `742.0000` | `267.0000` | `0.144000` | `1050..2550` | `3.44 / 3.44`* | `0.96` | `1.79` | `2.58` | `3.07` |
| `9` | Kailh Magnetic God *(alias of Jade)* | `jade` | `3.40` | `700` | `858.7900` | `292.1942` | `0.113086` | `986..2650` | `3.40 / 3.40` | `0.87` | `1.71` | `2.54` | `3.06` |
| **`10`** | Hejin Low-Profile *(UNINITIALIZED!)* | `null` | `3.40` (fallback) | — | — | — | — | — | **`0.00` (DEAD KEY)** | — | — | — | — |
| **`11`** | Gateron Low-Profile *(UNINITIALIZED!)* | `null` | `3.40` (fallback) | — | — | — | — | — | **`0.00` (DEAD KEY)** | — | — | — | — |

*\*Type 8 (`huano`) peaks at `3.44 mm` without false-touch prevention because `350 - 344 = 6 > 5` misses the `0x08015FC0` boost window; with false-touch prevention enabled (`> 3.34 mm`), it snaps to `3.50 mm`.*
- **Monotonicity:** All 6 active curves (`0..9`) are strictly non-decreasing across `x = 0..N` (verified exhaustively in `analyze_firmware.py`).
- **Why this matters for Phase 7:** Because the curves are steep near rest (`0..25%` ADC swing covers `~50–57%` of physical travel), a 3.4 mm switch on type 4 (`wanci`, $B=174.4$) reads ~0.25–0.30 mm deeper at mid-stroke than on type 3 (`jade`, $B=292.2$) even at the same bottom-out! And `madctl` MUST block or warn against setting switch types `10` or `11` on stock v1.01!

---

## 9. Settings Storage & Flash Wear Analysis

### 9.1 Complete 256 KB Flash Memory Map

| Address Range | Size | Pages (2 KB) | Purpose |
|---|---:|---|---|
| `0x08000000 .. 0x08007FFF` | 32 KB | 0–15 | DuckBread custom IAP bootloader (`373B:210D`) |
| `0x08008000 .. 0x0800FFFF` | 32 KB | 16–31 | **EasyFlash V4.1.0 ENV partition** (`EF_START_ADDR = 0x08008000`, `ENV_AREA_SIZE = 0x8000`) |
| `0x08010000 .. 0x080237FF` | 78 KB | 32–70 | Stock v1.01 application (`78,724` B payload; ends `0x08023383`) |
| `0x08023800 .. 0x0803BFFF` | 98 KB | 71–119 | Free application flash headroom (total app slot = 176 KB) |
| `0x0803C000 .. 0x0803FFFF` | 16 KB | 120–127 | **QMK wear-leveling EEPROM backing store** (8 KB logical EEPROM) |

### 9.2 EasyFlash ENV Keys (`0x08008000..0x0800FFFF`, 32 KB = 16 × 2 KB Sectors)

Each blob has a paired 2-byte magic key (`*_mg`, value `0x1223` = valid, `0xFFFF` = erased):

| ENV Key | RAM Address | Size (B) | Contents | Triggered By |
|---|---|---:|---|---|
| `ef_ar_cfg` | `0x20005F24` | `774` (`0x306`) | `cal_rest[70]` (140 B) + `cal_bot[70]` (140 B) + `actuation[70]` (140 B) + `rt_on[70]` (70 B) + `rt_rel[70]` (140 B) + `rt_press[70]` (140 B) + `dz_top` (2 B) + `dz_bot` (2 B) | `SET 0x01..0x07, 0x0B`, `SET 0x0D/0x0E` (only when `flash_op & 2`), `0x19` cal finish |
| `ef_dks_cfg` | `0x2000622A` | `320` (`0x140`) | 20 DKS slots × 16 B | `SET 0x0F` |
| `ef_sta_cfg` | `0x2000636A` | `70` (`0x46`) | Per-key switch type `switch_types[70]` | `SET 0x10` sub-field `2` (`SAVE_CFG`) |
| `ef_gdmc_cfg` | `0x20006720` | `189` (`0xBD`) | Per-key custom RGB colors (63 LEDs × 3 B) | `SET 0x12` |
| `ef_rs_socd_cfg` | `0x2000650E` | `220` (`0xDC`) | 20 Rappy Snappy / SOCD slots × 11 B | `SET 0x20` |

### 9.3 QMK Wear-Leveling EEPROM (`0x0803C000..0x0803FFFF`, 16 KB Backing / 8 KB Logical)
- Logical EEPROM cache in SRAM: `0x200014D0 .. 0x200034CF` (`8,192` bytes, `0x2000`).
- Layout: `0x00` QMK magic (`0xFEE6`), `0x04` `keymap_config` (WinLock bit 4, NKRO bit 7), `0x25` `eeconfig_kb` (5 B: `rgbArea`, `wasd`, `mac`, `false_touch`, `competitive`), keymaps (4 × 70 × 2 B = 560 B), 40 Vial tap-dance entries, **`0x03EE` (`1006`)..`0x1000` (`4096`)**: 16 VIA macros (`3,091` B).
- **Wear Implications:**
  - **Both storage engines are log-structured wear-leveled!**
  - EasyFlash appends 4-byte-aligned records across **16 × 2 KB sectors (32 KB)** before garbage-collecting; one `ef_ar_cfg` write (~800 B with header) consumes ~2.5% of the partition, so a sector erase occurs only once every ~35–40 full saves.
  - Note that `SET 0x0D`/`0x0E` **ignores `flash_op == 1` (`FLASH_ERASE`)** and only invokes `ef_set_env_blob` on `flash_op == 2` (`FLASH_WRITE`). However, single-key `SET 0x01..0x07`/`0x0B` writes **all 774 bytes** of `ef_ar_cfg` on every single packet — so bulk writes (`0x0D`/`0x0E`) are ~70× gentler on flash than per-key `0x03`/`0x07` loops!
  - QMK wear-leveling writes 2-byte inverted delta logs across 16 KB (8 × 2 KB sectors) and only consolidates/erases when the 16 KB backing log fills up.

---

## 10. Ghidra Readiness Notes

### 10.1 Exact Ghidra Import Parameters
- **File:** `D:\Madlions\research\firmware\stock\app_0x08010000.bin` (raw binary)
- **Language / Processor:** `ARM:LE:32:Cortex` (Thumb-2 / ARMv7E-M with FPv4-SP)
- **Base Address (Flash `.text`/`.rodata`/`.data` LMA):** `0x08010000` (length `0x13384`, `r-x`)
- **Additional Memory Blocks to Create in Ghidra Memory Map:**
  - `BOOTLOADER`: `0x08000000`, len `0x8000` (`r-x`, uninitialized)
  - `EASYFLASH_ENV`: `0x08008000`, len `0x8000` (`r--`, uninitialized)
  - `QMK_WL_EEPROM`: `0x0803C000`, len `0x4000` (`r--`, uninitialized)
  - `SRAM_STACK`: `0x20000000`, len `0x0C00` (`rw-`, uninitialized)
  - `SRAM_DATA`: `0x20000C00`, len `0x035C` (`rw-`, initialize by copying bytes from `0x08023028..0x08023384`!)
  - `SRAM_BSS_HEAP`: `0x20000F5C`, len `0x170A4` (`rw-`, uninitialized; top `0x20018000`, boot magic at `0x20017FFC`)
  - `PERIPH`: `0x40000000`, len `0x10000000` (`rw-`, volatile)
  - `PPB`: `0xE0000000`, len `0x00100000` (`rw-`, volatile)
- **Recommended SVD:** Artery `AT32F405xx_v2.svd` (from ArteryTek AT32F402/405 BSP / CMSIS pack).

### 10.2 Key Verified Function & Data Symbols

| Address | Symbol / Role |
|---|---|
| `0x08010200` | `_crt0_entry` (ChibiOS ARMv7-M startup) |
| `0x08012654` | `adc_dma_callback` (12-ch circular DMA ISR + PB3..PB5 mux advance) |
| `0x0801280C` | `hall_hw_init` (9 ADC pins + PB3..PB5 mux + 72 filters + TMR2 GPT) |
| `0x08012FEC` | `matrix_scan` (rail guard + 8×9 Hall scan + curve + deadzone + RT + DKS + SOCD) |
| `0x08013798` | `easyflash_init` (EasyFlash V4.1.0; `EF_START_ADDR = 0x08008000`, 32 KB) |
| `0x080148CC` | `ef_erase_all_configs` (wipes all 5 EasyFlash keys) |
| `0x08014A64` | `ar_cfg_set_single` (`SET 0x01..0x07, 0x0B`) |
| `0x08014B90` / `0x08014C40` | `ar_cfg_set_rt_buf` (`0x0E`) / `ar_cfg_set_actuation_buf` (`0x0D`) |
| `0x080151B0` / `0x080151DC` / `0x08015258` | `mixaxle_set_key` / `mixaxle_set_all` / `mixaxle_set_buf` (`0x10`) |
| `0x080153E4` / `0x080154F0` | `calibration_start` (`0x18`) / `calibration_finish` (`0x19`) |
| `0x08015894`, `0x08015964`, `0x08015A34`, `0x08015B1C`, `0x08015C04`, `0x08015D50` | Switch-type `adc_to_travel` functions (types `4, 6, 5, 7, 8, 0..3/9`) |
| `0x08015E0C` | `switch_vtable_init` (populates `0x20001260[0..9]`; leaves `[10..11]` NULL) |
| `0x08015F6C` / `0x08015FC0` | `adc_to_travel_dispatch` / `bottom_travel_boost_1p007` |
| `0x0801600C` | `dynamic_rest_bottom_tracker` (runtime auto-calibration) |
| `0x080164C0` | `via_command_kb` (`96 96 96 xx` + `02/03 96 SS` + `03 96 96` dispatcher) |
| `0x08016DC4` / `0x08016E30` | `jump_to_iap_bootloader` (`0x08000000`) / `jump_to_rom_dfu` (`0x1FFFA400`) |
| `0x08019086` | `main` (QMK main loop) |
| `0x08019D70` | `backing_store_init` (QMK 16 KB embedded-flash wear-leveling at `0x0803C000`) |
| `0x0801B906` / `0x0801BA34` | `aw20216s_init` / `aw20216s_flush` (SPI3 RGB matrix driver) |
| `0x0801BB60` | `vial_handle_cmd` (`0xFE` Vial v6 dispatcher) |
| `0x0801D364` | `raw_hid_receive` (top-level VIA `0x01..0x13` + Vial `0xFE` + vendor fallback) |
| `0x0801FDE0` | `at32_clock_init` (`12 MHz HEXT -> 196 MHz SCLK`) |
| `0x08020F40` | `OTGHS1_IRQHandler` (`IRQ77`) |

### 10.3 Remaining Candidates for Deeper Ghidra Decompilation
- Exact DKS (`0x08012938` / `0x080132A4..0x080133B4`) and Rappy Snappy / SOCD (`0x080133E0..0x08013420` & `0x0801372A`) priority/conflict state machines (useful if Phase 7 adds custom SOCD/DKS diagnostics or firmware mods).
- Exact `adc_filter` outlier-rejection algorithm (`0x080124CC..0x080127F8`) to quantify filter latency in samples at 4 kHz board scan rate.
- Exact `AW20216S` per-LED physical coordinate table (`0x080221A1`) and VialRGB effect table (useful if Phase 5 Milestone 4 or Phase 7 needs exact LED indices).
