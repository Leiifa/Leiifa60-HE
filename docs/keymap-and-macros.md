# Keymap and macros

This guide explains key layers, remapping, physical matrix positions, and macro storage on the MAD60 HE V2.

The protocol details below describe Stock HE 1.01 and the **Change Key Setting** and **Macro Setting** tabs in `hub.f.gg`. The Rust implementation lives in `src/features/keymap.rs`. When you upgrade to LeiifaMLv2, the board expands from 1 onboard profile to 4 profiles P1 to P4, 32 advanced key slots per profile, and 128-node macros.

## Layers

The MAD60 HE V2 holds 4 key layers, where each layer is a full map of key actions. The `hub.f.gg` site uses two different sets of names for the same 4 layers:

| Layer | Role | Label in Change Key tab | Label in Advanced Key tab |
| :--- | :--- | :--- | :--- |
| 0 | Base keys in Windows mode | Normal Layer | Win Base |
| 1 | Keys held with Fn in Windows mode | FN1 | Win Fn |
| 2 | Base keys in Mac mode | FN2 (Mac) | Mac Base |
| 3 | Keys held with Fn in Mac mode | FN3 | Mac Fn |

Only 1 base layer is active at a time, either layer 0 for Windows or layer 2 for Mac. Pressing Fn plus M toggles between them. The Fn key on layer 0 activates layer 1 while held, and the Fn key on layer 2 activates layer 3 while held.

You can check which base layer is active with `get_active_layer`. The keyboard returns a bit mask, which is a compact byte where individual bits flag active layers. Values 1 and 2 mean Windows mode, and values 4 and 8 mean Mac mode. No USB command switches the base layer directly. Use the Win/Mac shortcut key or the Mac mode toggle on the Other Settings tab instead. When you switch modes, the keyboard sends an unsolicited report and `hub.f.gg` reloads the active layer.

The `hub.f.gg` app opens the Change Key tab on whichever base layer is active.

## Changing a key

Pick a layer, pick a key, and pick its new function. Stock HE 1.01 saves single-key edits on each write with no separate Save button.

- `set_key(layer, row, col, code)` writes 1 key and matches what `hub.f.gg` sends on each click.
- `get_keymap` and `set_keymap` read or write all 4 layers at once across 20 packets in each direction. The `hub.f.gg` app uses this bulk transfer when connecting and when applying a saved profile.
- `reset_key` restores 1 key to its factory code. Keys that have no factory assignment on that layer become transparent.
- `reset_keymap` restores all 4 layers to factory defaults and waits 3 seconds. It leaves macros, lighting, and travel settings untouched, which helps recover from a broken remap.

A transparent key passes the press through to the layer below it. Clearing a key in `hub.f.gg` sets it to transparent so an Fn layer key falls through to its base layer function.

Both `hub.f.gg` and `madctl` refuse two hazardous keycodes: `0x7C00`, which jumps to the bootloader, and `0x7C03`, which wipes settings. Blocking them prevents an accidental key press from resetting the board.

## Available keycodes

The `hub.f.gg` interface sorts keycodes into five groups. The full table lives in `KEYCODES` inside `src/features/keymap.rs`.

**Keyboard Key.** Standard full-size keyboard keys from `0x04` to `0xE7`, including letters, numbers, F1 to F12, number pad keys and number pad Enter, arrows, Insert, Home, End, Page Up, Page Down, Print Screen, Scroll Lock, Pause, Caps Lock, Num Lock, both Ctrl, Shift, Alt, and Windows keys, and the Menu key.

**System.** Media, operating system, and ISO layout keys:

| Code | Key | Notes |
| :--- | :--- | :--- |
| `0xA8`, `0xA9`, `0xAA` | Mute, Volume up, Volume down | All systems |
| `0xAE`, `0xAD` | Play-pause, Stop | All systems |
| `0xAC`, `0xAB` | Previous track, Next track | All systems |
| `0xBD`, `0xBE` | Screen brightness up, down | All systems |
| `0xB2` | Calculator | Labeled "Computer" in `hub.f.gg`, Windows only |
| `0xB1` | Mail | Not supported on macOS |
| `0xAF` | Media player | Windows only |
| `0xB3` | This PC or File Explorer | Windows only |
| `0xB4` | Search | Windows only |
| `0xB5`, `0xB6`, `0xB7` | Browser home, back, forward | Windows only |
| `0xB8`, `0xB9`, `0xBA` | Browser stop, refresh, favorites | Windows only |
| `0x32` | Extra `#` key on ISO boards | Labeled "µ*" in `hub.f.gg` |
| `0x64` | Extra `\` key on ISO boards | Labeled "< >" in `hub.f.gg` |

**Macro Key.** Codes `0x7700` to `0x770F` trigger macro slots M1 to M16.

**Light Effect.** Codes `0x7820` to `0x782A` toggle lighting, step through effects, adjust hue, change brightness, and change animation speed. Side light keys listed in `hub.f.gg` apply only to the NANO 68 and do nothing on the MAD60 HE V2.

**Expand.** Layer toggles, mouse actions, macOS keys, and MADLIONS hardware switches:

| Code | Action |
| :--- | :--- |
| `0x0001` | Transparent, uses the layer below |
| `0x5221` | Win Fn, hold for layer 1 |
| `0x5223` | Mac Fn, hold for layer 3 |
| `0xCD` to `0xD0` | Move mouse pointer up, down, left, right |
| `0xD1`, `0xD2`, `0xD3` | Left, right, middle mouse click |
| `0xD4`, `0xD5` | Mouse back, forward button |
| `0xD9` to `0xDC` | Scroll up, down, left, right |
| `0xC1`, `0xC2` | Mission Control, Launchpad on macOS |
| `0x7E01` | Swap WASD and arrow keys |
| `0x7E02` | Switch Windows and Mac mode |
| `0x7E03` | Lock the Windows key |
| `0x7E04` | Switch between all-key and 6-key rollover |

**Advanced keys.** Advanced keys also appear inside the keymap when read back, though you configure them on the Advanced Key tab rather than the Change Key tab:

| Codes | Meaning |
| :--- | :--- |
| `0x5700` to `0x5713` | Hold and click MT slots 0 to 19 |
| `0x5714` and up | Toggle TGL slots |
| `0x7E05` to `0x7E18` | DKS slots 0 to 19 |
| `0x7E1A` to `0x7E2D` | Rappy Snappy and SOCD slots 0 to 19 |

## Key matrix positions

The keyboard addresses keys by matrix row and column across 5 rows and 14 columns. That yields 70 matrix slots, of which 61 hold physical keys. Run `madctl watch` and press any key to print its row and column.

| Row | Column and legend |
| :--- | :--- |
| 0 | 0 Esc, 1 1, 2 2, 3 3, 4 4, 5 5, 6 6, 7 7, 8 8, 9 9, 10 0, 11 `-`, 12 `=`, 13 Backspace |
| 1 | 0 Tab, 1 Q, 2 W, 3 E, 4 R, 5 T, 6 Y, 7 U, 8 I, 9 O, 10 P, 11 `[`, 12 `]`, 13 `\` |
| 2 | 0 Caps Lock, 1 A, 2 S, 3 D, 4 F, 5 G, 6 H, 7 J, 8 K, 9 L, 10 `;`, 11 `'`, 13 Enter |
| 3 | 1 Left Shift, 3 Z, 4 X, 5 C, 6 V, 7 B, 8 N, 9 M, 10 `,`, 11 `.`, 12 `/`, 13 Right Shift |
| 4 | 0 Left Ctrl, 1 Left Win, 2 Left Alt, 6 Space, 9 Right Alt, 10 Menu, 11 Right Ctrl, 12 Fn |

Nine slots have no physical key: `2,12`, `3,0`, `3,2`, `4,3`, `4,4`, `4,5`, `4,7`, `4,8`, and `4,13`. The `hub.f.gg` app stores spare settings inside the first three empty slots, so do not remap them.

### Factory Fn layers

On Windows Fn layer 1, Esc sends backtick, 1 through `=` send F1 to F12, Tab toggles lighting, Q and A raise and lower brightness, W and S step to the next and previous effect, E and D step hue forward and back, N toggles 6-key and all-key rollover, M switches Windows and Mac mode, Right Shift swaps WASD and arrows, and Left Win locks the Windows key.

On Mac Fn layer 3, the same shortcuts apply except Left Win has no Windows-key lock, and extra media keys sit on R for Launchpad, T and Y for screen brightness down and up, U, I, and O for previous, play-pause, and next track, P for mute, and `[` and `]` for volume down and up.

On Mac base layer 2, Left Win and Left Alt swap so Command sits next to Space, and Right Alt becomes Right Command.

## Macros

A macro is a recorded list of key presses, key releases, and delays. Assign M1 to M16 to any key to play a macro once per press. Repeat-while-held and loop-N-times options in MADLIONS software belong to mice and do not exist on the MAD60 HE V2 macro page.

- **Slot count.** The keyboard reports its slot count through `get_macro_count`. The `hub.f.gg` app exposes 16 slots.
- **Shared memory.** All macros share one buffer whose byte size comes from `get_macro_buffer_size`. Each press or release uses 3 bytes, each wait uses 4 bytes, and each macro adds 1 terminating byte. The `set_macros` function rejects any set that exceeds the buffer.
- **Delay limits.** Each wait accepts 1 to 65278 ms. The `hub.f.gg` input box allows typing up to 65535, but values above 65278 encode incorrectly. Any delay whose low byte is `0xFF`, such as 255 or 511, reads back 1 ms shorter because of the firmware encoding.
- **Supported steps.** Each step can hold 1 normal key, a modifier, or a mouse button. The `hub.f.gg` recorder stores pairs of a press or release followed by a wait.
- **Swapped mouse side buttons.** In the `hub.f.gg` macro editor, "forward" writes `0xD4` and "back" writes `0xD5`, which reverses its own Expand key list where `0xD4` is back. If mouse side buttons fire backward inside a macro, swap them in the editor.

Saving a macro in `hub.f.gg` or via `set_macro` reads the entire macro buffer, replaces the edited slot, and writes the full buffer back to the board.

### Macro byte encoding

Macros sit back to back in memory, each terminated by a `0x00` byte. An empty slot is a single `0x00` byte. Every action step starts with `0x01`:

| Bytes | Step |
| :--- | :--- |
| `01 01 kk` | Tap 8-bit key `kk` |
| `01 02 kk` | Press 8-bit key `kk` |
| `01 03 kk` | Release 8-bit key `kk` |
| `01 04 lo hi` | Wait in milliseconds, computed as `(lo - 1) + (hi - 1) * 256` |
| `01 05 id class` | Tap 16-bit keycode |
| `01 06 id class` | Press 16-bit keycode |
| `01 07 id class` | Release 16-bit keycode |

The `hub.f.gg` editor writes only press, release, and wait in pairs. If it encounters another step type, it reports a format error and asks you to re-record the macro. Bytes without a `0x01` prefix represent plain ASCII text written by tools such as VIA. The `madctl` tool reads those text bytes, while `hub.f.gg` does not.

## Safe reads on startup

These commands read state without modifying the keyboard:

- Keymap bulk read uses 20 packets of `12 <offset> 1C`.
- Macro reads send `0C`, `0D`, and then `0E <offset> 1C` until all macros finish.
- Active base layer read sends `02 96 13`.

Layer count `11` and single-key read `04 <layer> <row> <col>` are also read-only, though `hub.f.gg` assumes 4 layers and skips them.

The `madctl` tool does not offer VIA `10` to clear all macros. It also blocks VIA `0A` for settings wipe, VIA `0B` for bootloader jump, vendor `03 96 15` for factory reset, and vendor channel `98` for firmware updates.

## Packet table

All packets are 32 bytes, zero-padded. Offsets and keycodes are big-endian, meaning high byte first.

| Direction | Bytes | Meaning |
| :--- | :--- | :--- |
| To keyboard | `11` | Read layer count. Not sent by `hub.f.gg`. |
| From keyboard | `11 04` | Reports 4 layers. |
| To keyboard | `04 LL RR CC` | Read 1 key on layer `LL`, row `RR`, column `CC`. |
| From keyboard | `04 LL RR CC hi lo` | Returns keycode `hi lo`. |
| To keyboard | `05 LL RR CC hi lo` | Write 1 key and save at once. |
| To keyboard | `12 oo oo 1C` | Read 28 keymap bytes from offset 0 through 532. |
| From keyboard | `12 oo oo 1C` plus 28 bytes | Returns 14 keycodes ordered by layer and row. |
| To keyboard | `13 oo oo 1C` plus 28 bytes | Write 14 keycodes across 20 packets with no pauses. |
| To keyboard | `06` | Reset all 4 layers to factory defaults. Wait 3 seconds. |
| To keyboard | `02 96 13` | Read active base layer. |
| From keyboard | `02 96 13 mm` | Mask `01` or `02` means Windows layer 0, `04` or `08` means Mac layer 2. |
| From keyboard, unsolicited | `02 96 14 tt` | Sent when an Fn shortcut changes state: 1 base layer, 2 WASD swap, 3 Mac mode, 4 Win lock, 5 rollover. |
| To keyboard | `0C` | Read macro slot count. |
| From keyboard | `0C nn` | Reports `nn` macro slots. |
| To keyboard | `0D` | Read macro buffer size. |
| From keyboard | `0D hi lo` | Reports buffer size in bytes. |
| To keyboard | `0E oo oo 1C` | Read 28 macro bytes at offset `oo oo`. |
| From keyboard | `0E oo oo nn` plus `nn` bytes | Returns `nn` macro bytes. |
| To keyboard | `0F oo oo nn` plus `nn` bytes | Write up to 28 macro bytes with no pauses. |
