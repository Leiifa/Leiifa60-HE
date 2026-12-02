# MAD60 HE V2 (`61TR_8K_REV2.0`) — J2 SWD Header & BOOT0 Pinout Trace Notes

> **Scope & Safety Discipline**
> - Derived **strictly** from visual copper trace inspection of the archived macro PCB photos (with high-contrast / histogram-equalized zoom crops) and the official Artery `AT32F405 / AT32F402` LQFP64 datasheet pinout.
> - **Zero physical hardware interaction** was performed.
> - **Mandatory Rule:** Visually confirmed top-layer traces are strictly separated from inner-layer / copper-pour nets below. **Always perform the unplugged multimeter continuity checks in Section 5 before connecting any SWD probe or jumpering `BOOT0`.**

Annotated visual reference diagram:
- [`pcb-recovery-pinout-annotated.png`](../../mad60he%20v2%20ultimate%20Guidance/Mad60he%20v2/Hardware/images/pcb-recovery-pinout-annotated.png)

Source macro photos inspected:
- `pcb-mcu-u2-at32f405.jpg` (`U2` LQFP64 `V6T50C-7` = `AT32F405RCT7` + `R8` `103` resistor above Pin 60)
- `pcb-swd-header-j2.jpg` (4-hole gold SWD header `J2` + `LED49`, `C6`, `R4` `123`, `R11`/`R12` `103`)
- `pcb-overview-left.jpg` (rotated 90° CCW to match macro orientation; exposes `R8` silkscreen and both pads unobstructed by foam tape)
- `pcb-crystal-12mhz.jpg` (`X1` `12.000 MHZ` crystal + `C4`/`C5` + `R7` `103` + gold `3.3V` test pad)

---

## 1. Board Orientation & Verified `AT32F405RCT7` (LQFP64) Pinout

Viewing the **back (solder side) of the PCB** with `U2` oriented as in `pcb-mcu-u2-at32f405.jpg` and `pcb-swd-header-j2.jpg`:
- **`U2` Pin 1 circular dot** is at the **top-left** corner of the IC body.
- Pin numbering proceeds **counter-clockwise (16 pins per edge, 64 total)**:
  - **Left edge (top → bottom):** Pins **1–16** (`X1` `12.000 MHZ`, `R7`, and `3.3V` gold test pad lie to the left)
  - **Bottom edge (left → right):** Pins **17–32** (`C11` at bottom-left)
  - **Right edge (bottom → top):** Pins **33–48** (`J2`, `C6`, and `R4` lie to the right)
  - **Top edge (right → left):** Pins **49–64** (`R8` sits directly above Pin 60; `LED49` sits to the upper-right)

### Verified Key `AT32F405RCT7` (LQFP64) Pins

| Pin # | Edge & Position | Official Name | Reset / Default Function | PCB Role / Context on `61TR_8K_REV2.0` |
|---:|---|---|---|---|
| **1** | Left, 1st from top | `VDD` | Digital 3.3 V supply | Decoupled to GND by top MLCC beside `X1` |
| **5** | Left, 5th from top | `PF0 / HEXT_IN` | External crystal oscillator input | Direct top-layer trace to `X1` (`12.000 MHZ`) + `C5` |
| **6** | Left, 6th from top | `PF1 / HEXT_OUT` | External crystal oscillator output | Direct top-layer trace to `X1` (`12.000 MHZ`) + `C4` |
| **7** | Left, 7th from top | `NRST` | Active-low system reset (internal weak pull-up) | Traces left toward `R7` (`103` = 10 kΩ) beside `X1` |
| **34** | Right, 2nd from bottom | `OTGHS1_R` | Internal HS USB PHY reference bias resistor | Direct top-layer trace right to `R4` (`123` = 12 kΩ ±1%) |
| **35–36** | Right, 3rd–4th from bottom | `OTGHS1_D-` / `OTGHS1_D+` | On-chip 480 Mbit/s USB 2.0 HS PHY data pair | Parallel differential pair routing right between `C6` and `R4` toward USB-C |
| **46** | Right, 3rd from top | **`PA13 / SWDIO`** | SWD Data I/O (default after reset, internal pull-up) | **Direct top-layer trace → `J2` Hole 2** |
| **47** | Right, 2nd from top | `VSS` | Digital ground | No top-layer trace heading right |
| **48** | Right, 1st from top | `VDD` | Digital 3.3 V supply | No top-layer trace heading right |
| **49** | Top, rightmost (1st from right) | **`PA14 / SWCLK`** | SWD Clock (default after reset, internal pull-down) | **Direct top-layer trace around top-right corner → `J2` Hole 3** |
| **60** | Top, 5th from left (12th from right) | **`PF11 / BOOT0`** | Sampled on reset for boot mode; `PF11` input pull-down after reset | **Direct vertical top-layer trace → `R8` (`103` = 10 kΩ) bottom pad** |
| **63** | Top, 2nd from left | `VSS` | Digital ground | Ground pin |
| **64** | Top, 1st from left | `VDD` | Digital 3.3 V supply | Digital supply pin |

> **Note on `AT32F405` `OTGHS` & ROM DFU:** Because `X1` is a confirmed **`12.000 MHZ`** crystal and the `AT32F405` System Memory BootROM (`0x1FFFA400`, 20 KB) natively supports USB DFU on both `OTGFS1` and `OTGHS1`, asserting `BOOT0` (`PF11`, Pin 60) HIGH on reset/power-up enumerates native Artery ROM USB DFU (**`2E3C:DF11`**) directly over the keyboard's USB-C port.

---

## 2. `J2` 4-Hole SWD Header Pinout (Left → Right)

> **Silkscreen Note:** The 4-hole unpopulated gold through-hole header itself has **no printed `J2` label** on the black solder mask (the white `U2` silkscreen sits at the top-right corner of the MCU next to `LED49`'s `R`/`G` cathode markers). It is tracked as **`J2`** across project documentation for consistency.

**Exact Orientation Reference:** Back of PCB, **`U2` on the LEFT**, **`LED49` ABOVE** (silkscreen inverted), **`C6` & `R4` (`123`) BELOW**. Numbering **Hole 1 → Hole 4 from LEFT (closest to `U2`) to RIGHT (farthest from `U2`)**:

| Hole (L → R) | Signal / Role | MCU Pin | Visual Top-Layer Evidence | Status |
|---:|---|---|---|---|
| **Hole 1** *(leftmost, closest to `U2`)* | **Likely `3.3V` (`VDD` / `VTREF`)** | Inner / bottom layer feed *(verify `3.3V` vs `NRST`)* | Crisp dark anti-pad moat on 9 / 12 / 3 o'clock (isolated from top pour). **100% visible** vertical trace exits **6 o'clock** straight down into **`C6` left pad** (large bulk MLCC decoupling cap whose right pad connects to the top copper pour). | **Trace to `C6`: CONFIRMED** · **Net (`3.3V`): VERIFY DMM** |
| **Hole 2** *(2nd from left)* | **`SWDIO` (`PA13`)** | **`U2` Pin 46** | **100% visible** end-to-end top-layer copper track leaving `U2` Pin 46 (3rd pin down on right edge), running horizontally right directly above Hole 1, bending 45° down-right, and entering Hole 2 at ~10:30. Full dark anti-pad moat on 3 / 6 / 9 o'clock. | **100% VISUALLY CONFIRMED** |
| **Hole 3** *(3rd from left)* | **`SWCLK` (`PA14`)** | **`U2` Pin 49** | **100% visible** end-to-end top-layer copper track leaving `U2` Pin 49 (rightmost pin on top edge), exiting around the top-right package chamfer, running horizontally right beneath `U2` and `LED49` silkscreens, bending 45° down-right, and entering Hole 3 at ~11:30. Full dark anti-pad moat on 3 / 6 / 9 o'clock. | **100% VISUALLY CONFIRMED** |
| **Hole 4** *(rightmost, farthest from `U2`)* | **Likely `GND`** | Top-layer copper pour | **Zero dark anti-pad moat** on 12, 3, or 6 o'clock (directly contrast against the crisp dark moats around Holes 1, 2, and 3 in equalized macro zoom). Directly flooded into the same top-layer copper pour that connects to **`C6` right pad** and adjacent ground stitching vias. | **Pour flood: CONFIRMED** · **Net (`GND`): VERIFY DMM** |

---

## 3. `BOOT0` (`PF11`, Pin 60) & Resistor `R8` (`103` = 10 kΩ)

Cross-referencing `pcb-mcu-u2-at32f405.jpg` (macro of Pin 60 → resistor bottom pad) with `pcb-overview-left.jpg` rotated 90° CCW (where the foam tape is removed and the resistor silkscreen is fully visible):

- **Designator & Value:** **`R8`**, SMD resistor marked **`103`** (**10 kΩ**), oriented vertically directly above `U2` Pin 60.
- **`R8` BOTTOM Pad (closer to `U2`, facing Pin 60):**
  - **100% VISUALLY CONFIRMED** straight vertical top-layer copper track running directly from **`U2` Pin 60** (5th pin from left on top edge) straight up into the **bottom solder pad of `R8`**.
  - This is the **`BOOT0` (`PF11`)** signal node.
- **`R8` TOP Pad (farther from `U2`, away from Pin 60):**
  - Exposed in `pcb-overview-left.jpg`: no outgoing signal trace northward; sits directly adjacent to the top-layer copper ground pour as the **`GND`** side of the 10 kΩ pull-down resistor.
  - **VERIFY WITH MULTIMETER** before touching any power jumper!
- **Nearby `3.3V` Source:**
  - The large silkscreened gold **`3.3V`** test pad sits immediately to the **left of `X1` (`12.000 MHZ`)** (`pcb-crystal-12mhz.jpg`, main 3.3 V LDO `U30` rail).

---

## 4. Strict Separation: 100% Confirmed vs. Multimeter-Confirm Items

### 100% Visually Confirmed on Top-Layer Copper
1. **`U2` Pin 46 (`PA13 / SWDIO`) ↔ `J2` Hole 2** — unbroken, directly traced top-layer copper track.
2. **`U2` Pin 49 (`PA14 / SWCLK`) ↔ `J2` Hole 3** — unbroken, directly traced top-layer copper track.
3. **`U2` Pin 60 (`PF11 / BOOT0`) ↔ `R8` (`103`) bottom pad** — unbroken vertical top-layer copper track.
4. **`J2` Hole 1 (6 o'clock) ↔ `C6` left pad** — unbroken vertical top-layer copper track; Hole 1 is isolated from the top copper pour.
5. **`J2` Hole 4** — directly flooded into the surrounding top-layer copper pour (no anti-pad moat on 12/3/6 o'clock), sharing the pour with `C6` right pad.
6. **`U2` Pins 5–6 (`PF0`/`PF1`) ↔ `X1` (`12.000 MHZ`)** and **`U2` Pin 7 (`NRST`) → left toward `R7` (`103`)**.
7. **Gold `3.3V` test pad** — clearly labeled on silkscreen immediately left of `X1`.

### Must Confirm With Multimeter (Unplugged, Power OFF) Before Probing
1. **`J2` Hole 4 = `GND`:** Confirm **~0 Ω** continuity between **Hole 4** and the **USB-C metal shield** or silkscreened **`GND`** test pad (near USB-C).
2. **`J2` Hole 1 = `3.3V` (`VDD` / `VTREF`), NOT `NRST`:**
   - Confirm **~0 Ω** continuity between **Hole 1** and the gold **`3.3V`** test pad (left of `X1`) and `U2` Pin 1 / Pin 48 / Pin 64 (`VDD`).
   - Confirm **OPEN / high resistance** between **Hole 1** and `U2` Pin 7 (`NRST` / `R7`) to rule out an `NRST` header pin.
   - Confirm **Hole 1 ↔ Hole 4** is **NOT ~0 Ω** (capacitive charge curve across `C6`, settling to kΩ).
3. **`R8` (`103`) Polarity (`BOOT0` vs `GND`):**
   - **`R8` TOP pad ↔ `GND`** (USB-C shield): expect **~0 Ω**.
   - **`R8` BOTTOM pad ↔ `GND`**: expect **~10 kΩ** (value of `R8`).
   - **`R8` BOTTOM pad ↔ `R8` TOP pad**: expect **~10 kΩ**.

---

## 5. Safe Bench Verification & Recovery Checklist (Future Phase)

1. **Multimeter verification first (keyboard completely UNPLUGGED):** run all three checks in Section 4 above and record the measured ohms before plugging anything in.
2. **Safe `BOOT0` ROM USB DFU test (`2E3C:DF11`):**
   - Use a **1 kΩ current-limiting resistor** in series between the gold **`3.3V`** test pad (left of `X1`) and **`R8` BOTTOM pad** (closer to `U2` Pin 60). Using a 1 kΩ series resistor guarantees that even an accidental slip onto `R8`'s top (`GND`) pad limits fault current to `3.3 mA` instead of dead-shorting the LDO.
   - Hold the `1 kΩ` bridge onto `R8` bottom pad while plugging in USB-C, hold ~1 second, then release.
   - Verify the PC enumerates **Artery DFU (`VID 2E3C`, `PID DF11`)** (non-destructive check; unplug to return to stock firmware).
3. **First SWD connection (backup before any erase/write):**
   - Connect probe **`GND` → `J2` Hole 4**, **`SWDIO` → `J2` Hole 2**, **`SWCLK` → `J2` Hole 3**, and (if probe requires `VTREF` sense only — **do not back-power the board from the probe while USB-C is plugged in**) **`VTREF` → `J2` Hole 1**.
   - Inspect AT32F405 **FAP (Flash Access Protection)** first via Artery ICP Programmer or pyOCD (`--pack ArteryTek.AT32F402_405_DFP.*.pack -t at32f405rct7`).
   - If FAP is Level 0 (unlocked), **immediately dump the full 256 KB flash (`0x08000000`–`0x0803FFFF`)** — especially the irreplaceable 32 KB vendor bootloader (`0x08000000`–`0x08007FFF`) and EasyFlash partition (`0x08008000`–`0x0800FFFF`) — before ever erasing or flashing custom firmware.
