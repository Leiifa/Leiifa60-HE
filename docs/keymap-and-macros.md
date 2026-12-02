# Keymap and macros (MAD60 HE V2)

This covers two tabs of the official web driver: **Change Key Setting** and
**Macro Setting**. Everything here was taken from that web driver's code. Code
lives in `src/features/keymap.rs`.

## Layers

The keyboard holds 4 layers. A layer is a full set of key functions. The
web app names them two different ways; this is what they really are:

| # | What it is | Change Key tab | Advanced Key tab |
|---|---|---|---|
| 0 | Keys in Windows mode | Normal Layer | Win Base |
| 1 | Keys while you hold Fn in Windows mode | FN1 | Win Fn |
| 2 | Keys in Mac mode | FN2 (Mac) | Mac Base |
| 3 | Keys while you hold Fn in Mac mode | FN3 | Mac Fn |

Only one base layer is in use at a time: 0 (Windows) or 2 (Mac). Fn + M
switches between them. The Fn key on layer 0 is "Win Fn" (hold for layer 1) and
on layer 2 it is "Mac Fn" (hold for layer 3).

**Which base layer is active** can be read with `get_active_layer`. The
keyboard answers with a bit mask; the web app turns 1 or 2 into "Windows" and 4
or 8 into "Mac". There is no command to set it directly; use the Win/Mac key or
the Mac-mode switch on the Other Settings tab. When you switch, the keyboard
sends a short notice on its own, and the web app re-reads the layer.

The web app opens the Change Key tab on whichever base layer is active.

## Changing a key

Pick a layer, pick a key, pick what it should do. The change is saved in the
keyboard at once. You do not need to press save.

- `set_key(layer, row, col, code)` changes one key. This is what the web app
  sends each time you click.
- `get_keymap` / `set_keymap` read or write all 4 layers in one go (20 packets
  each way). The web app reads the keymap this way when it opens, and writes it
  this way when you load a saved profile.
- `reset_key` puts one key back to its factory function. Keys that have no
  factory function on that layer become "transparent".
- `reset_keymap` puts all 4 layers back to factory and waits 3 seconds. It does
  not touch macros, lighting or travel settings. Use it if a remap left you
  with a keyboard you cannot type on.

"Transparent" means "do what the layer below does". Clearing a key in the web
app sets it to transparent, so on a Fn layer the key keeps its normal function.

Two key codes are refused: 0x7C00 (jump to bootloader) and 0x7C03 (wipe
settings). The web app never offers them, and a stray press would reflash-mode
or wipe the keyboard.

## What you can put on a key

The web app groups keys into five tabs. Full table with codes: `KEYCODES` in
the source.

**Keyboard Key.** Any normal key from a full-size keyboard: letters, numbers,
F1-F12, number pad (including number pad Enter), arrows, Insert/Home/End/Page
keys, Print Screen, Scroll Lock, Pause, Caps Lock, Num Lock, both Ctrl, Shift,
Alt and Windows keys, and the Menu key. Codes 0x04-0xE7.

**System.** Media and app keys:

| Code | Key | Notes |
|---|---|---|
| 0xA8 / 0xA9 / 0xAA | Mute / Volume up / Volume down | |
| 0xAE / 0xAD | Play-pause / Stop | |
| 0xAC / 0xAB | Previous / Next track | |
| 0xBD / 0xBE | Screen brightness up / down | |
| 0xB2 | Calculator | web app says "Computer"; Windows only |
| 0xB1 | Mail | not on Mac |
| 0xAF | Media player | Windows only |
| 0xB3 | This PC / File Explorer | Windows only |
| 0xB4 | Search | Windows only |
| 0xB5 / 0xB6 / 0xB7 | Browser home / back / forward | Windows only |
| 0xB8 / 0xB9 / 0xBA | Browser stop / refresh / favorites | Windows only |
| 0x32 | Extra # key on ISO boards | label "µ*" |
| 0x64 | Extra \ key on ISO boards | label "< >" |

**Macro Key.** M1 to M16 play macro slots 1-16. Codes 0x7700-0x770F.

**Light Effect.** 0x7820 lights on/off, 0x7821 / 0x7822 next / previous
effect, 0x7823 / 0x7824 colour forward / back, 0x7827 / 0x7828 brighter /
dimmer, 0x7829 / 0x782A effect faster / slower. The web app also lists side
light keys, but only for the NANO 68; they do nothing on this board.

**Expand.**

| Code | Key |
|---|---|
| 0x0001 | Transparent (use the layer below) |
| 0x5221 | Win Fn: hold for layer 1 |
| 0x5223 | Mac Fn: hold for layer 3 |
| 0xCD-0xD0 | Move mouse pointer up / down / left / right |
| 0xD1 / 0xD2 / 0xD3 | Left / right / middle click |
| 0xD4 / 0xD5 | Mouse back / forward button |
| 0xD9-0xDC | Scroll up / down / left / right |
| 0xC1 / 0xC2 | Mission Control / Launchpad (macOS) |
| 0x7E01 | MADLIONS: swap WASD and arrow keys |
| 0x7E02 | MADLIONS: switch Windows / Mac mode |
| 0x7E03 | MADLIONS: lock the Windows key |
| 0x7E04 | MADLIONS: switch between all-key and 6-key rollover |

**Advanced keys** also live in the keymap, but you make them on the Advanced
Key tab, not here. If you read the keymap you will see them as:

| Codes | Meaning |
|---|---|
| 0x5700-0x5713 | Hold/Click (MT) slots 0-19 |
| 0x5714 and up | Toggle (TGL) slots |
| 0x7E05-0x7E18 | DKS slots 0-19 |
| 0x7E1A-0x7E2D | Rappy Snappy / SOCD slots 0-19 |

## Key positions

Keys are addressed by matrix row and column (5 x 14 = 70 slots, 61 real keys).
Run `madctl watch` and press a key to see its position.

| Row | Keys (col: legend) |
|---|---|
| 0 | 0 Esc, 1 1, 2 2, 3 3, 4 4, 5 5, 6 6, 7 7, 8 8, 9 9, 10 0, 11 -, 12 =, 13 Backspace |
| 1 | 0 Tab, 1 Q, 2 W, 3 E, 4 R, 5 T, 6 Y, 7 U, 8 I, 9 O, 10 P, 11 [, 12 ], 13 \ |
| 2 | 0 Caps Lock, 1 A, 2 S, 3 D, 4 F, 5 G, 6 H, 7 J, 8 K, 9 L, 10 ;, 11 ', 13 Enter |
| 3 | 1 Left Shift, 3 Z, 4 X, 5 C, 6 V, 7 B, 8 N, 9 M, 10 ,, 11 ., 12 /, 13 Right Shift |
| 4 | 0 Left Ctrl, 1 Left Win, 2 Left Alt, 6 Space, 9 Right Alt, 10 Menu, 11 Right Ctrl, 12 Fn |

Empty slots: 2,12 / 3,0 / 3,2 / 4,3 / 4,4 / 4,5 / 4,7 / 4,8 / 4,13. The web
app uses the first three as spare storage for other settings. Do not remap
them.

### Factory Fn layers

Windows Fn (layer 1): Esc = `, 1-0 - = = F1-F12, Tab = lights on/off,
Q / A = brighter / dimmer, W / S = next / previous effect, E / D = colour
forward / back, N = 6-key / all-key rollover, M = Windows / Mac, Right Shift =
swap WASD and arrows, Left Win = Windows key lock.

Mac Fn (layer 3): same as above, plus R = Launchpad, T / Y = screen dimmer /
brighter, U / I / O = previous / play-pause / next track, P = mute,
[ / ] = volume down / up. No Windows key lock.

Mac base (layer 2) swaps Left Win and Left Alt (so Command sits next to
Space), and Right Alt becomes right Command.

## Macros

A macro is a recorded list of key presses, key releases and waits. Put M1-M16
on a key to play it. Each press of the key plays the macro once. The
"repeat while held" and "loop N times" options you may have seen in MADLIONS
software are for their mice; this keyboard's macro page does not have them.

- **Slots:** the keyboard reports how many (`get_macro_count`); the web app
  shows 16.
- **Space:** all macros share one memory block (`get_macro_buffer_size`).
  Each press or release costs 3 bytes, each wait 4 bytes, each macro 1 more.
  `set_macros` refuses a set that does not fit.
- **Waits:** 1 to 65278 ms per step. The web app's box says up to 65535, but
  values above 65278 are stored wrong. Values where the last two hex digits are
  FF (255, 511, ...) come back 1 ms shorter. That is how the web app stores
  them too.
- **What can go in a step:** one normal key, a modifier, or a mouse button.
  The web app records each step as "press or release, then wait".
- **Mouse buttons in the macro editor:** the web app's "forward" writes 0xD4
  and "back" writes 0xD5, the opposite of its own key list (where 0xD4 is back).
  If your mouse side buttons come out swapped in a macro, that is why.

Saving a macro in the web app reads all macros, swaps the one you changed, and
writes the whole block back. `set_macro` does the same.

### How a macro is stored

Macros sit one after another, each ending in a 0 byte. An empty slot is just
the 0. Each step starts with 0x01:

| Bytes | Step |
|---|---|
| `01 01 kk` | tap key kk |
| `01 02 kk` | press key kk |
| `01 03 kk` | release key kk |
| `01 04 lo hi` | wait; ms = (lo - 1) + (hi - 1) x 256 |
| `01 05 id class` | tap a 16-bit key code |
| `01 06 id class` | press a 16-bit key code |
| `01 07 id class` | release a 16-bit key code |

The web app writes only press, release and wait, always as pairs: press or
release, then a wait. If it finds anything else it says the macro format is
wrong and asks you to record it again. Bytes without the 0x01 prefix are plain
text characters (other tools such as VIA write those); this tool reads them,
the web app cannot.

## What the web app reads when it opens the keyboard

These are pure reads with no side effects, safe to send at any time:

- Keymap: 20 x `12 <offset> 1C`.
- Macros: `0C`, `0D`, then `0E <offset> 1C` until all macros are found.
- Active base layer: `02 96 13`.

Also pure reads, but the web app does not send them: `11` (layer count, it
assumes 4) and `04 <layer> <row> <col>` (one key).

Not used and not offered: VIA `10` (clear all macros). Blocked everywhere in
this tool: VIA `0A` (wipe settings), VIA `0B` (bootloader), vendor `03 96 15`
(factory reset), vendor channel `98` (firmware update).

## Packet table

All packets are 32 bytes, zero-padded. Offsets are big-endian byte offsets.
Key codes in the keymap are big-endian (class, id).

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `11` | layer count (not sent by the web app) |
| from keyboard | `11 04` | 4 layers |
| to keyboard | `04 LL RR CC` | read one key |
| from keyboard | `04 LL RR CC hi lo` | its key code |
| to keyboard | `05 LL RR CC hi lo` | set one key (saved at once) |
| to keyboard | `12 oo oo 1C` | read 28 keymap bytes at offset (0, 28, ... 532) |
| from keyboard | `12 oo oo 1C` + 28 bytes | 14 key codes, layer by layer, row by row |
| to keyboard | `13 oo oo 1C` + 28 bytes | write 14 key codes; 20 packets, no pauses |
| to keyboard | `06` | reset all 4 layers to factory; web app waits 3 s |
| to keyboard | `02 96 13` | read active base layer |
| from keyboard | `02 96 13 mm` | mask: 01/02 = Windows (layer 0), 04/08 = Mac (layer 2) |
| from keyboard, unasked | `02 96 14 tt` | something changed on the keyboard; tt = 1 base layer, 2 WASD swap, 3 Mac mode, 4 Win lock, 5 rollover |
| to keyboard | `0C` | macro slot count |
| from keyboard | `0C nn` | nn slots |
| to keyboard | `0D` | macro memory size |
| from keyboard | `0D hi lo` | size in bytes |
| to keyboard | `0E oo oo 1C` | read 28 macro bytes at offset |
| from keyboard | `0E oo oo nn` + nn bytes | macro bytes |
| to keyboard | `0F oo oo nn` + nn bytes | write macro bytes (nn up to 28), no pauses |
