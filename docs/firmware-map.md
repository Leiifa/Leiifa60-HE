# Firmware map: MAD60 HE V2, HE firmware 1.01

Checked on 2026-11-30 against the keyboard itself (USB ID 373B:1122, VIA protocol 9).
Only read requests were sent. The full snapshot is in `backups/full-2026-11-30.json`.

## Why this exists

The web driver supports dozens of MADLIONS boards and decides what to show by model
name and firmware version. A command that works on one board can mean something else
on another, or on a newer firmware. madctl only writes what was checked on this
firmware. If the keyboard reports any other HE version, every write is refused
(reads still work) until the table in `src/features/firmware.rs` is updated.
`--unverified-firmware` overrides this. Take a backup first if you use it.

## What this firmware supports

| Feature | Supported | Notes |
|---|---|---|
| Keymap, 4 layers | yes | Windows base, Windows Fn, Mac base, Mac Fn |
| Macros | yes | 16 slots, 3091 bytes of memory |
| Backlight effect, brightness, speed, colour | yes | 21 effects |
| Per-key colours (Custom effect) | yes | Need the save command to stick |
| Case light | **no** | Not fitted on this board; the request answers with zeros |
| Actuation, rapid trigger, deadzone | yes | 0.01 mm resolution |
| Switch type per key | yes | All keys report type 4 (3.5 mm) from the factory |
| Calibration, live key depth | yes | |
| Competitive mode, false-touch prevention | yes | |
| WASD swap, Mac mode, Win lock, NKRO | yes | |
| DKS, hold/tap, toggle | yes | Hold/tap and toggle are stored as Vial tap-dance slots |
| Rappy Snappy / SOCD pairs | yes | 20 slots |
| Travel-range report (`02 96 24`) | **no** | Answers with zeros; the limits come from the switch type instead |

## Blocked in madctl

madctl never sends these, `raw` included:

- `0A`: wipes all VIA settings (EEPROM reset)
- `0B`: puts the keyboard into flashing mode (bootloader)
- `06`: resets the whole keymap. Use `madctl keymap reset` for one key instead.
- `03 96 15`: factory reset of every setting
- anything with second byte `98`: the firmware-update channel

A few "get" requests change state. `02 96 10 .. .. 01` opens a switch-type config
session. `raw` only sends requests on its known-read list unless `--write` is given.

## Things that differ from what you'd expect

- **Spare matrix slots.** The 5×14 matrix has 70 positions but only 61 keys. The web
  app uses the first empty slot, (2,12), to hold the default actuation and rapid
  trigger values its sliders start from. `--all` in madctl means the 61 real keys.
  Bulk writes put back whatever is already stored in the empty slots.
- **The 3.5 mm limit comes from the web app, not the hardware.** The firmware stores
  distances in 0.01 mm units and accepts switch type 5 (4.0 mm). The web app hard-codes
  type 4 for this model.
- **Brightness** goes up to 200 internally. The web app shows it as a percentage,
  and its 59% is 117.

## Writes confirmed on this keyboard

| Area | Test | Result | Date |
|---|---|---|---|
| Backlight effect | Colour `#002720` → `#270426` from the GUI | Read back matches; the web driver shows it; still there after unplugging. Saved without any save command. | 2026-12-01 |
| Switch type | B and C set to type 5 (4.0 mm) | Refused (status `02` at byte 7) outside a config session. Works as: `02 96 10 00 00 01` (open session), `03 96 10 RR CC 05 TT` per key (status `00`), `03 96 10 00 00 02` (save). Read back shows type 5; still type 5 after unplugging. After recalibration a full press reads 3.99 mm on B and C (3.50 mm on the stock keys); raw sensor swing unchanged. Later: Z X V also type 5 and L, ' type 3 (3.4 mm Raptor switches); after recalibration and a power cycle they read 4.00 and 3.40 mm. The reading always follows the type, never the real switch. | 2026-12-01 |
| Actuation, rapid trigger, deadzone | Single-key writes on K (`03 96 03`, `03 96 07`), deadzone 0.12/0.16 (`03 96 0B`), then bulk 70-position buffer writes (`0D`, `0E`) changing Esc, K and Fn | Read-back matches; a full settings diff shows only the intended values; the empty slot (2,12) keeps its stored values; all survive unplugging; bulk restore from a backup matches it exactly. Deadzone takes 0.02 mm steps. | 2026-12-01 |

Everything else is still read-verified only (Roadmap Phase 3).

## Probe log (request → reply, trailing zeros trimmed)

| Request | Reply | Decoded |
|---|---|---|
| `01` | `01 00 09` | VIA protocol 9 |
| `02 96 00` | `02 96 00 00 00 01 01` | HE firmware 1.01 |
| `11` | `11 04` | 4 layers |
| `02 96 13` | `02 96 13 01` | Windows layers active |
| `02 96 11` | `02 96 11 00 00 00 00 01` | WASD swap off, Mac off, Win lock off, NKRO on |
| `02 96 1D` | `02 96 1D 00` | False-touch prevention off |
| `02 96 1E` | `02 96 1E 01` | Competitive mode on |
| `02 96 0B` | `02 96 0B 00 0A 00 0A` | Deadzone 0.10 mm top, 0.10 mm bottom |
| `02 96 03 02 01` | `… 02 01 00 96` | A key actuation 1.50 mm |
| `02 96 07 02 01` | `… 02 01 01 00 14 00 14` | A key RT on, 0.20 / 0.20 mm |
| `02 96 0D 00 00 00 00 0C` | `… 0C 00 96 00 96 …` | 12 keys of actuation, 1.50 mm |
| `02 96 10 00 00 04 00 00 17` | `… 17 04 04 04 …` | Switch type 4 on every key |
| `02 96 1C 00 00 00 1D 04` | `… 0C 3F 00 00 00 0C 1E …` | Live sensor ~3100, depth 0.00 mm |
| `02 96 1F 00 00 00 1D 04` | `… 01 01 01 01` | Keys calibrated |
| `02 96 24` | `02 96 24` + zeros | Not implemented |
| `08 41` | `08 41 02 00 26 00 27 20 75` | Solid, speed 38, colour #002720, brightness 117 (59%) |
| `08 45 00 00 08` | `08 45 00 00 08` + zeros | Per-key colours row 0, all black |
| `02 96 21` | `02 96 21` + zeros | No case light |
| `02 96 0F 00 00 01 00` | echo + zeros | DKS slot 0 empty |
| `FE 0D 01 00` | `FE 0D 01 00 00 00 00 00 00 C8` | Tap-dance slot 0 empty, timer 200 ms |
| `02 96 20 00 00 01 00 00 00` | `… 00 00 00 96 01 00 FF FF FF FF 00` | Pair slot 0 unused (default travel 1.50 mm, keys unset) |
| `0C` | `0C 10` | 16 macro slots |
| `0D` | `0D 0C 13` | 3091 bytes macro memory |
| `0E 00 00 1C` | echo + zeros | Macro memory empty |
| `12 00 00 1C` | `… 00 29 00 1E 00 1F …` | Keymap: Esc, 1, 2, … |
