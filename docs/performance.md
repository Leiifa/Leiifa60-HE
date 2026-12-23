# Performance and calibration

This guide explains actuation points, Rapid Trigger, deadzones, calibration, and performance switches on the MAD60 HE V2.

The protocol tables and limits below describe Stock HE 1.01 and the official `hub.f.gg` web configurator, which drives the MAD60 HE V2 with its DuckBread driver. Where `hub.f.gg` uses unclear English labels, this guide uses plain names and notes the `hub.f.gg` label in quotes.

When you run LeiifaMLv2 instead of Stock HE 1.01, the actuation range expands to 0.10 to 4.00 mm in 0.01 mm steps, Rapid Trigger runs true 0.01 mm Continuous Rapid Trigger with split press and release distances, and the board stores mixed 3.4, 3.5, and 4.0 mm switch curves onboard.

## LeiifaMLv2 v2.14 performance controls (`0xEF` / `0xF0`, `PRF1`)

LeiifaMLv2 v2.14 adds onboard performance controls exposed in both Leiifa60 HE and Leiifa60 HE Web under **Actuation**:

- **False-touch prevention (`PERF_FLAG_ANTI_TOUCH`, bit 0):**
  - **OFF (gaming default):** Smooth zero-cliff `0.10 mm` gaming gate (`enter=6`, `exit=4`, linear ramp `4..12`) paired with a 3-sample median spike filter at rest.
  - **ON:** Raises the smooth rest shield (`enter=12`, `exit=8`, linear ramp `8..20`) so heavy resting fingers or casual typing do not trigger unintended actuations.
- **Hyper-Tachyon Priority Keys (`PERF_FLAG_HYPER_TACHYON`, bit 1):**
  - Allows selecting up to 8 keys (keys `0..60`, stored in a little-endian `uint64_t` bitmask) to interleave after each background mux state whenever **Tachyon Mode** is enabled.
  - Selected priority keys scan at `~12–21 kHz` (`~21 kHz` for 1–2 keys in 1 mux, `~16 kHz` for 2-mux pairs, `~12 kHz` for 4-key WASD) using `1/4` active EMA smoothing, while the remaining keys stay on the `~4.55 kHz` (`16 µs` full-fidelity mux settling) background sweep.
- **Protocol & flash persistence:** Raw HID commands `0xEF` (`COMMAND_GET_PERF_CONFIG`) and `0xF0` (`COMMAND_SET_PERF_CONFIG`) read and write a 16-byte packed `perf_config_t` payload (`flags`, 7 zero bytes, LE `u64` `priority_key_mask`). Settings persist in the 28-byte `"PRF1"` wear-leveled record at `WL_VIRTUAL_SIZE - 112` (offset `8080`).

## How a Hall-effect key registers a press

1. **Magnetic sensor.** A Hall-effect sensor sits under each switch. As you press the key, the magnet inside the switch stem moves closer to the sensor. The analog-to-digital converter, or ADC, reads the sensor voltage as a raw number. That raw number varies by switch and sensor, so the firmware cannot use it without calibration.
2. **Calibration.** The keyboard stores two raw sensor readings for each key, one at rest and one at full bottom-out. Using those two endpoints, the firmware converts every raw reading into a travel depth. If calibration is wrong on a key, actuation and Rapid Trigger will also be wrong on that key.
3. **Millimeters.** Using the switch type, which defines total travel and the magnetic curve of that switch, the firmware converts the raw number into a depth in 0.01 mm steps. Every other trigger setting works in millimeters.
4. **Deadzones.** The firmware ignores a small band directly below rest and a small band directly above bottom-out. Those bands stop tiny mechanical wobbles from registering as presses or releases.
5. **Actuation and Rapid Trigger.** With Rapid Trigger off, the key registers down when travel crosses your actuation point and releases when travel rises back above it. With Rapid Trigger on, the key still activates first at your actuation point. After that, the key releases as soon as you lift by the release distance and activates again as soon as you press down by the press distance anywhere in the stroke.

## Limits in Stock HE 1.01 and `hub.f.gg`

On Stock HE 1.01, `hub.f.gg` sets every slider limit from the default switch type 4, which is the 3.5 mm Wanci switch. It ignores per-key switch types, and the Stock HE 1.01 version does not change these bounds.

| Setting | Competitive mode off | Competitive mode on |
| :--- | :--- | :--- |
| Actuation range | 0.10 to 3.50 mm | 0.10 to 3.50 mm |
| Actuation step | 0.02 mm | 0.01 mm |
| Rapid Trigger range | 0.02 to 3.50 mm | 0.01 to 3.50 mm |
| Rapid Trigger step | 0.01 mm | 0.01 mm |
| Deadzone range | 0.00 to 1.00 mm | 0.00 to 1.00 mm |
| Deadzone step | 0.02 mm | 0.02 mm |

The Rapid Trigger slider in `hub.f.gg` reaches 3.51 mm in the interface, then clips every value down to 3.50 mm before sending the packet. The `madctl` command-line tool rejects out-of-range or off-step values instead of clipping them.

Stock HE 1.01 lists these switch types if you swap switches:

| Type | Switch | Max actuation | Max RT |
| :--- | :--- | :--- | :--- |
| 3 | Ciyu | 3.40 mm | 3.40 mm |
| 4 | Wanci, factory default | 3.50 mm | 3.50 mm |
| 5 | Hejin Magnetic Amber | 4.00 mm | 4.00 mm |
| 6 | Hejin Magnetic Amber PRO | 3.50 mm | 3.50 mm |
| 7 | TTC eSports | 3.40 mm | 3.40 mm |
| 8 | Huano Omega | 3.50 mm | 3.50 mm |
| 9 | Kailh magnetic | 3.40 mm | 3.40 mm |
| 10 | Hejin low-profile, uninitialized in Stock HE 1.01 | 3.30 mm | 3.30 mm |
| 11 | Gateron low-profile, uninitialized in Stock HE 1.01 | 3.30 mm | 3.30 mm |

In our first hardware backup at `backups/factory-2026-11-30.json`, most keys shipped with 1.50 mm actuation, Rapid Trigger enabled at 0.50 mm press and 0.50 mm release, and 0.10 mm top and bottom deadzones. The `hub.f.gg` site does not publish factory defaults.

## Actuation point

The `hub.f.gg` interface labels this setting "Trigger Travel". It sets how far down you must press a key before it registers. Lower values react sooner, but resting fingers and light brushes may trigger keys by accident. Players often set movement keys between 0.30 and 1.00 mm and keep typing keys near 1.50 to 2.00 mm.

- On Stock HE 1.01, the range is 0.10 to 3.50 mm in 0.02 mm steps, or 0.01 mm steps with Competitive mode enabled.
- Actuation is stored per key. The `hub.f.gg` app rewrites all 70 matrix positions whenever you save a change.

In the packet tables below, big-endian means high byte first, and `u16` means an unsigned 16-bit integer.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `02 96 0D 00 00 OO OO NN` | Read actuation from big-endian offset `OO OO` for `NN` keys. The `hub.f.gg` app reads 12 keys per request. |
| From keyboard | `02 96 0D 00 00 OO OO NN` plus 2 bytes per key from byte 8 | Each key depth in 0.01 mm units, big-endian. |
| To keyboard | `03 96 0D 00 00 OO OO 0B FF` plus 22 data bytes | Write 11 keys. Flag `FF` is 1 on the first packet to erase, 2 on the last packet to save, and 0 otherwise. |
| Pause | 200 ms | Wait after the first packet and after the last packet. |
| To keyboard | `02 96 03 RR CC` | Read 1 key at row `RR` and column `CC`. Reply depth sits at bytes 5 and 6. |
| To keyboard | `03 96 03 RR CC HH LL` | Write 1 key. The `hub.f.gg` app does not send this command. |

## Rapid Trigger

The `hub.f.gg` interface labels this setting "Fast trigger mode (RT)". With Rapid Trigger enabled, a key resets as soon as you lift it and triggers again as soon as you push down, without waiting to cross the static actuation point. This speeds up repeated taps and counter-strafing.

- Rapid Trigger turns on or off per key.
- **Press distance** is labeled "Rapid trigger travel" in `hub.f.gg`. It sets how far a released key must travel down to trigger again.
- **Release distance** is labeled "Quickly reset your travel" in `hub.f.gg`. It sets how far a pressed key must travel up to release.
- On Stock HE 1.01, the range is 0.02 to 3.50 mm in 0.01 mm steps, or down to 0.01 mm in the `hub.f.gg` UI when Competitive mode is on. Small values below 0.15 mm may trigger from finger tremor. Start around 0.20 to 0.30 mm, lower it in steps until stray presses appear, and raise it by one step.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `02 96 0E 00 00 OO OO NN` | Read Rapid Trigger for `NN` keys. The `hub.f.gg` app reads 4 keys per request. |
| From keyboard | Header plus 5 bytes per key from byte 8 | Byte `on`, release as `u16` in 0.01 mm units, press as `u16` in 0.01 mm units. |
| To keyboard | `03 96 0E 00 00 OO OO 04 FF` plus 20 data bytes | Write 4 keys using the same `FF` erase and save flag as actuation. |
| Pause | 200 ms | Wait after the first packet and after the last packet. |
| To keyboard | `02 96 07 RR CC` | Read 1 key. Reply puts `on` at byte 5, release at bytes 6 and 7, and press at bytes 8 and 9. |
| To keyboard | `03 96 07 RR CC ON RH RL PH PL` | Write 1 key. The `hub.f.gg` app does not send this command. |

## Deadzone

In `hub.f.gg`, the **Advanced Settings** button inside the Rapid Trigger panel opens only the deadzone dialog. It holds no other Rapid Trigger options.

- **Top deadzone** is labeled "Press (trigger)" in `hub.f.gg`. It ignores the top band of travel directly below rest. Raise it if keys trigger from desk bumps or resting fingers.
- **Bottom deadzone** is labeled "Lift (reset)" in `hub.f.gg`. It ignores the bottom band of travel directly above bottom-out. Raise it if a key held at the bottom flickers off and on with Rapid Trigger enabled.
- The range is 0.00 to 1.00 mm in 0.02 mm steps, shared across all keys. At 0.00 mm, `hub.f.gg` warns that small vibrations may register as presses or releases.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `02 96 0B` | Read deadzone. |
| From keyboard | `02 96 0B TH TL BH BL` | Top deadzone at bytes 3 and 4, bottom deadzone at bytes 5 and 6, in 0.01 mm units. |
| To keyboard | `03 96 0B TH TL BH BL` | Write both deadzones. |

## False touch prevention

In `hub.f.gg`, this toggle appears as "False touch prevention mode" in the Performance sub-tab under Performance. Turn it on if desk vibration causes accidental presses at low actuation settings, or if switch stem wobble up to 0.10 mm causes stray releases near bottom-out. The firmware smooths sensor readings near the bottom of the keystroke. This toggle has no firmware version gate on the MAD60 HE V2.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `02 96 1D` | Read toggle state. |
| From keyboard | `02 96 1D VV` | `VV` is 0 for off and 1 for on. |
| To keyboard | `03 96 1D VV` | Write toggle state. The change applies at once. |

## Competitive mode

In `hub.f.gg`, turning on Competitive mode unlocks 0.01 mm actuation steps and 0.01 mm Rapid Trigger sliders in the interface. Hardware inspection of Stock HE 1.01 shows that this toggle does not change scanning speed, and Stock HE 1.01 still clamps Rapid Trigger to 0.02 mm across most of the keystroke. LeiifaMLv2 replaces this behavior with true 0.01 mm Continuous Rapid Trigger.

The `hub.f.gg` app shows Competitive mode whenever the board reports a model name other than "MAD60 HE", "MAD68 HE", or "MAD 60 HE". Because this keyboard reports "MAD60 HE V2", `hub.f.gg` displays the toggle without checking the firmware version.

Turning Competitive mode off does not rewrite stored per-key settings. The `madctl` tool refuses to disable Competitive mode while any key uses a Rapid Trigger distance below 0.02 mm so your board never holds values outside the standard Stock HE 1.01 limits.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `02 96 1E` | Read toggle state. |
| From keyboard | `02 96 1E VV` | `VV` is 0 for off and 1 for on. |
| To keyboard | `03 96 1E VV` | Write toggle state. The change applies at once. |

## Calibration

Calibration records the rest position and bottom-out position for every key. Run calibration after swapping switches, after changing switch types, or whenever a key triggers early, late, or not at all.

1. Start calibration.
2. Press each key slowly all the way down, hold for about 1 second, and release. Repeat 2 to 3 times per key.
3. Wait until each key reports done, shown in green in `hub.f.gg`.
4. Finish calibration so the keyboard saves the values to flash.

During calibration, `hub.f.gg` polls live readings every 150 ms. After you finish, it waits 500 ms and then reads the calibrated flags.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `03 96 18` | Start calibration. |
| To keyboard | `02 96 1C 00 00 OO OO 04` | Read live calibration data, 4 keys per request. |
| From keyboard | Header plus 5 bytes per key from byte 8 | Raw sensor `u16`, depth `u16` in 0.01 mm units, and done flag. |
| To keyboard | `03 96 19` | Finish and save. Wait 500 ms. |
| To keyboard | `02 96 1F 00 00 OO OO 18` | Read calibrated flags, 24 keys per request. |
| From keyboard | Header plus 1 byte per key from byte 8 | Non-zero means the key is calibrated. |

## Unsolicited keyboard reports

When you toggle a switch using an Fn shortcut on the MAD60 HE V2 under Stock HE 1.01, the board sends `02 96 14 TT` on its own. Code `TT` is 1 for default layer, 2 for WASD and arrow swap, 3 for Mac mode, 4 for Windows-key lock, and 5 for rollover mode. None of these codes signal performance settings. Stock HE 1.01 does not push a live sensor stream, so apps must poll `02 96 1C` for live depth.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| From keyboard | `02 96 14 TT` | An onboard Fn shortcut changed a switch state. |

## Safe reads on startup

The `hub.f.gg` app sends these read-only commands every time it connects to Stock HE 1.01. None of them modify settings.

| Request | What it reads |
| :--- | :--- |
| `02 96 00` | Stock HE protocol version at bytes 5 and 6, such as 1.01 |
| `02 96 0D 00 00 OO OO 0C` | Actuation points, 12 keys per packet |
| `02 96 0E 00 00 OO OO 04` | Rapid Trigger values, 4 keys per packet |
| `02 96 10 00 00 04 OO OO 17` | Switch types, 23 keys per packet |
| `02 96 0B` | Top and bottom deadzones |
| `02 96 1D` | False touch prevention state |
| `02 96 1E` | Competitive mode state |

The calibration reads `02 96 1C` and `02 96 1F` are also read-only, though `hub.f.gg` sends them only on the Calibration tab.

Do not send `02 96 10 00 00 01` as a harmless read. Even though it starts with `02`, it opens a switch-type editing session on the board.

## Commands in `hub.f.gg` that do not apply to the MAD60 HE V2

- AI Match `0x25`, physical keys switch `0x22`, travel info `0x24`, 0.001 mm deadzones, and the firmware-checked Competitive mode variant for the FGG MIX 68 HE belong to other keyboard families inside `hub.f.gg`.
- The DebugInfo and SynchronousInfo reports using IDs `0xA0` and `0xA1` belong to another keyboard family.
- Sub-commands `0x09`, `0x0A`, `0x16`, and `0x17` appear in the `hub.f.gg` source for real-time sensor reads, but the app never sends them and their byte layout is unknown.
- Command `0x08` is an older calibration command that `hub.f.gg` does not use on the MAD60 HE V2.

## Blocked commands in `madctl`

The `madctl` tool blocks these commands during normal operation to prevent accidental resets or firmware writes:

| Bytes | What it does |
| :--- | :--- |
| `03 96 15 ...` | Factory reset of all settings |
| `.. 98 ...` | Firmware update channel |
| `0A` | VIA EEPROM reset |
| `0B` | Jump to bootloader |
