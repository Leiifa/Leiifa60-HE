# Advanced keys and other settings

This guide explains Advanced Keys, onboard hardware switches, profiles, and reset tools on the MAD60 HE V2.

The protocol tables and limits below document Stock HE 1.01 across the **Advanced Key** tab, the **Performance** sub-tab under **Performance**, and the **Other Settings** tab in `hub.f.gg`. The Rust implementation lives in `src/features/advanced.rs`. When you upgrade to LeiifaMLv2, the board expands from 20 total slots across 1 profile to 32 advanced key slots per profile across 4 onboard profiles, or 128 slots total.

## The 20-key limit on Stock HE 1.01

Stock HE 1.01 supports at most 20 advanced keys in total. Every DKS, MT, TGL, RS, and SOCD binding counts toward that limit across all layers. The `hub.f.gg` interface displays this count as "Current binding item: 0/20".

## How Stock HE 1.01 stores advanced keys

Stock HE 1.01 stores advanced keys in two different ways, which affects how you back up, copy, or remove them:

- **DKS, MT, and TGL use keymap slots.** The board saves the trigger settings in a numbered slot and assigns a special keycode to the key on one specific layer. A DKS key on Win Base does nothing on Mac Base unless you assign it there too. DKS slots 0 to 19 map to keycodes `0x7E05` to `0x7E18`. MT slots 0 to 19 map to keycodes `0x5700` to `0x5713`. TGL slots 20 and above map to keycodes `0x5714` and above.
- **RS and SOCD use key-pair slots.** The board holds 20 pair slots that reference two physical keys by row and column without altering the keymap. The `hub.f.gg` app allows creating RS and SOCD pairs only on layer 0, Win Base.

Removing a DKS, MT, or TGL binding restores a normal keycode on that key. The old slot data stays in memory but no key references it.

Stock HE 1.01 allocates each new slot above the highest slot number in use and never reuses deleted gaps. If you run out of slot numbers, reset the keymap under Other Settings.

## Dynamic Keystroke

Dynamic Keystroke, or DKS, lets 1 physical key send up to 4 different keycodes based on how far you press it down and how far you lift it back up.

Stock HE 1.01 fixes 4 trigger points along the stroke:

| Point | Stroke phase | Depth shown in `hub.f.gg` |
| :--- | :--- | :--- |
| 1 | Pressing down past the upper point | 1.0 mm |
| 2 | Bottomed out | 3.0 mm |
| 3 | Lifting back up from bottom-out | 3.0 mm |
| 4 | Returning up past the upper point | 1.0 mm |

The `hub.f.gg` app does not let you move those 4 depths on Stock HE 1.01, and the USB packet has no field for custom depths.

For each of the 4 mapped keys, choose one action at each point:

- **Nothing.** Leave the key inactive at that point.
- **Tap.** Send a quick press and release at that point.
- **Hold until a later point.** Hold the key down starting at this point until travel reaches the chosen release point. In `hub.f.gg`, you drag the timeline bar to the right.

A hold occupies every point it spans, so the same mapped key cannot hold another action on those intermediate points.

For example, bind DKS on `W` with Key 1 set to `W` held from point 1 to point 4, and Key 2 set to `Left Shift` held from point 2 to point 3. A light press walks, a full press sprints, and lifting slightly stops sprinting while walking continues.

In firmware storage, each of the 4 mapped keys holds a keycode and a 10-bit timeline. Bit `3p` marks the key down at point `p + 1`, bit `3p + 1` keeps it down on the way to the next point, and bit `3p + 2` keeps it down through the next point. Bit 8 is unused. The Rust struct `DksBinding` converts between this bitmask and tap or hold actions.

## Hold and click

The `hub.f.gg` interface labels this feature "Hold/Click (MT) Key Magnetic Axis Advanced Keys". Mod-Tap, or MT, sends one key on a short tap and a different key when held.

For example, bind `Caps Lock` to send `Esc` on a tap and `Left Ctrl` when held.

- **Basic keys only.** Both the tap key and hold key must be standard keys such as letters, numbers, modifiers, or F-keys. The `hub.f.gg` app discards any other keycode.
- **Hold timer.** Set how long you must hold the key before it registers as a hold, from 10 to 1000 ms in 10 ms steps. The default is 10 ms.

A tap fires slightly later than a standard key because the keyboard must wait to see whether you hold the key. Enabling Rapid Trigger with a short release distance reduces that delay, but MT remains slower than a plain key. Avoid putting MT on keys where single-millisecond latency matters.

## Toggle switch

The `hub.f.gg` interface labels this feature "Toggle Switch (TGL)". A short press latches the assigned key down, and the next short press releases it. Holding the key works like a normal press.

For example, assign TGL to `Left Shift` so a single tap toggles walking or crouching without holding the key down.

- Any keycode can be assigned to TGL.
- The `hub.f.gg` app always writes a fixed 200 ms timer that cannot be changed.

## Rappy Snappy

Rappy Snappy, or RS, compares two keys at once. While both keys are pressed, only the deeper key registers. As soon as the other key presses deeper, it takes over.

For example, pair `A` and `D` for strafing. Hold `A`, then press `D` deeper so `D` takes over at once. Lift `D` and `A` resumes on the next scan.

Pair settings in `hub.f.gg`:

- **Two distinct keys.** Key 1 and Key 2 must be different physical keys.
- **Trigger travel.** Sets how deep either key must travel to activate, from 0.10 to 3.50 mm in 0.02 mm steps. Leaving the slider untouched uses your global actuation point.
- **Quick trigger.** Turns Rapid Trigger on for both keys in the pair.
- **Follow global.** The `hub.f.gg` app always sets this byte to 1 on new pairs and shows no toggle for it. Its firmware behavior is undocumented.

## SOCD

SOCD stands for Simultaneous Opposing Cardinal Directions. The `hub.f.gg` interface labels it "Sappy Tnappy (SOCD)". You pick two opposing keys such as `A` and `D` and choose what the board sends when both keys are pressed at the same time:

| Mode | Output when both keys are pressed |
| :--- | :--- |
| Last input priority | The key pressed most recently wins. |
| Absolute key 1 priority | Key 1 always wins. |
| Absolute key 2 priority | Key 2 always wins. |
| Neutral | Neither key is sent. |

Key selection, trigger travel, and quick trigger work the same as in RS. You must choose a mode before saving. On `hub.f.gg`, you cannot change the mode of an existing SOCD pair, so delete the pair and recreate it if you want a different mode.

Check your game and tournament rules before enabling SOCD. Several competitive games restrict SOCD and snap-tap input handling.

Stock HE 1.01 also contains mode 6, OKS, which fires one key when the other releases. Because `hub.f.gg` never exposes OKS on the MAD60 HE V2, `madctl` refuses to write mode 6.

## Keyboard switches

These four switches live in the **Performance** sub-tab under **Performance** in `hub.f.gg`. Stock HE 1.01 stores all of them in a single packet, so changing one requires reading the whole block, flipping one byte, and writing the block back.

| Switch | Behavior | Default |
| :--- | :--- | :--- |
| Swap WASD | Swaps `W`, `A`, `S`, `D` with the arrow keys. | Off |
| Mac mode | Switches the base layer to Mac Base on layer 2, swaps Win and Alt, sets F1 to F12 as media keys, and puts standard F-keys on Fn plus F1 to F12. | Off |
| Win lock | Disables the Windows key so accidental presses do not leave a game. | Off |
| 6-key rollover | Off enables full N-key rollover, or NKRO, so any number of keys register at once. On limits simultaneous presses to 6 keys for legacy BIOS screens or KVM switches. | Off, NKRO enabled |

Stock HE 1.01 stores NKRO with `nkro = 1` meaning all keys, and `hub.f.gg` inverts the bit when displaying the 6-key rollover toggle.

A fifth byte in the same packet holds `rgbArea`. When `rgbArea` is 1, the Lighting tab in `hub.f.gg` disables lighting controls. Both `hub.f.gg` and `madctl` preserve whatever `rgbArea` value they read back.

When you toggle any of these switches using an Fn shortcut on the keyboard, Stock HE 1.01 sends an unsolicited report `02 96 14 <type>` where 1 is layer, 2 is WASD swap, 3 is Mac mode, 4 is Win lock, and 5 is NKRO. The `hub.f.gg` app responds by re-reading the switch block.

False touch prevention and Competitive mode sit on the same page in `hub.f.gg` but use separate USB commands documented in [Performance and calibration](performance.md).

## Profiles

Stock HE 1.01 stores 1 active configuration on the keyboard. Profiles inside `hub.f.gg` live in browser storage, so switching profiles rewrites every setting to the board. The `madctl backup` and `madctl restore` commands do the same with local JSON files. LeiifaMLv2 replaces this with 4 onboard hardware profiles, P1 to P4.

## Other settings

- **Restore default key.** Resets every key on all 4 layers back to its factory keycode and removes every DKS, MT, and TGL assignment from the keymap. RS pairs, SOCD pairs, actuation, Rapid Trigger, and lighting stay unchanged. The `hub.f.gg` app waits 3 seconds after sending this command.
- **Restore factory settings.** Wipes all onboard settings. Blocked in `madctl`.
- **Firmware update.** Blocked in `madctl` on the Stock HE 1.01 channel.
- **Skin.** Changes only the keyboard graphic inside `hub.f.gg` and sends no packets to the keyboard.

## Packet table

All requests are 32 bytes, zero-padded, with hex values. Safe read means a read-only command that `hub.f.gg` sends on startup.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| Host to keyboard | `12 HH LL 1C` | Read 28 keymap bytes from offset `HHLL`. Twenty packets cover 4 layers by 5 rows by 14 columns. Safe read. |
| Keyboard to host | `12 HH LL 1C` plus 14 keycodes | Keycodes occupy 2 bytes each, big-endian, starting at byte 4. |
| Host to keyboard | `05 LY RR CC KH KL` | Write keycode `KHKL` to layer `LY`, row `RR`, column `CC`. |
| Host to keyboard | `02 96 0F 00 00 01 SS` | Read DKS slot `SS` from `0x00` to `0x13`. Safe read for slots referenced by the keymap. |
| Keyboard to host | `02 96 0F 00 00 01 SS` plus 4 x `T1 T2 KH KL` | Starting at byte 7, each mapped key holds 10-bit timeline `T1T2` and keycode `KHKL`. |
| Host to keyboard | `03 96 0F 00 00 03 SS` plus 4 x `T1 T2 KH KL` | Write DKS slot `SS`, then write keycode `7E (05 + SS)` to the key. |
| Host to keyboard | `FE 0D 01 II` | Read tap-dance slot `II`. Safe read for slots referenced by the keymap. |
| Keyboard to host | `FE 0D 01 II TH TL HH HL MH ML` | Tap keycode, hold keycode, and timer in milliseconds, all big-endian. |
| Host to keyboard | `FE 0D 02 II TH TL HH HL MH ML` | Write tap-dance slot. MT uses slots `0x00` to `0x13` with 10 to 1000 ms timers. TGL uses slot `0x14` and up with hold `0000` and timer `00C8` for 200 ms. Then write keycode `57 II` to the key. |
| Host to keyboard | `02 96 20 00 00 01 SS 00 SS` | Read RS or SOCD pair slot `SS` from `0x00` to `0x13`. Safe read across all 20 slots. |
| Keyboard to host | `02 96 20 00 00 01 SS MD ID TH TL GS RT R1 C1 R2 C2 LY` | Mode, ID, big-endian travel in 0.01 mm units, follow global, quick trigger, key 1 row and col, key 2 row and col, and layer. |
| Host to keyboard | `03 96 20 00 00 03 SS MD SS TH TL GS RT R1 C1 R2 C2 LY` | Write pair slot. Mode values are 0 none, 1 RS, 2 last input, 3 key 1 wins, 4 key 2 wins, 5 neutral, and 6 OKS unused. ID equals slot and layer is always 0. Deleting sets mode and all other fields to 0. |
| Host to keyboard | `02 96 11` | Read hardware switches. Safe read. |
| Keyboard to host | `02 96 11 RA WS MC WL NK` | `rgbArea`, WASD swap, Mac mode, Win lock, and NKRO where 1 means all keys. |
| Host to keyboard | `03 96 11 RA WS MC WL NK` | Write all five switch bytes. |
| Host to keyboard | `02 96 13` | Read active base layer. Safe read. |
| Keyboard to host | `02 96 13 MK` | Bit mask `01` or `02` for Windows layers, `04` or `08` for Mac layers. |
| Keyboard to host | `02 96 14 TY` | Unsolicited report sent when an Fn shortcut changes a switch on the keyboard. |
| Host to keyboard | `06` | Restore default keymap on all layers. Wait 3 seconds. |
| Host to keyboard | `03 96 15` | Restore factory settings. Blocked in `madctl`. |
| Host to keyboard | `xx 98 ...` | Firmware update channel. Blocked in `madctl`. |
| Host to keyboard | `0A`, `0B` | VIA EEPROM reset and bootloader jump. Blocked in `madctl`. |

Advanced-key writes require no start or save command, and `hub.f.gg` adds no delay between these packets.
