# Advanced keys and other settings

This covers the **Advanced Key** tab of the web driver, the on/off switches
under **Performance > Performance**, and the **Other Settings** tab.

Rust code: `src/features/advanced.rs`.

## The 20-key limit

You can have at most **20 advanced keys** in total. Every DKS, MT, TGL, RS and
SOCD entry counts as one, on any layer. The web driver shows this as
"Current binding item: 0/20".

## Where advanced keys live

There are two kinds of storage. This matters when you back up, copy or remove
them.

- **DKS, MT and TGL are keycodes.** The settings go into a numbered slot, and
  the key gets a special keycode that points at the slot. Because they are
  keycodes, they belong to one layer. A DKS on "Win Base" does nothing on
  "Mac Base" unless you put it there too.
  - DKS slot 0 to 19 = keycode `0x7E05` to `0x7E18`.
  - MT slot 0 to 19 = keycode `0x5700` to `0x5713`.
  - TGL slot 20 and up = keycode `0x5714` and up.
- **RS and SOCD are key pairs.** There are 20 pair slots. Each one names its
  two keys by position. Nothing changes in the keymap. The web driver only
  lets you set them on layer 0 ("Win Base").

Removing a DKS, MT or TGL from a key just puts a normal keycode back on that
key. The slot keeps its old contents but nothing uses it any more.

New slots are numbered upward from the highest one in use. Gaps from removed
keys are not reused. Reset the keymap (see Other Settings) if you run out.

## Dynamic Keystroke (DKS)

**What it does:** one key sends up to four different keys, depending on how
far you press it and how far you let it back up.

There are four points along the key's travel:

| Point | When | Depth shown in the web driver |
|---|---|---|
| 1 | Pressing down, passing the first point | 1.0 mm |
| 2 | Bottomed out | 3.0 mm |
| 3 | Starting to come back up from the bottom | 3.0 mm |
| 4 | Back up, passing the first point again | 1.0 mm |

The web driver does not let you move these points on this keyboard, and the
packet has no field for them.

For each of the four keys you choose what happens at each point:

- **Nothing.**
- **Tap:** a quick press and release of that key, right at that point.
- **Hold until point N:** the key goes down at this point and stays down until
  you reach a later point. In the web driver this is the bar you drag to the
  right.

A hold covers the points it passes over, so those points cannot have their
own action for the same key.

**Example:** put DKS on `W`. Key 1 = `W`, hold from point 1 until point 4. Key
2 = `Left Shift`, hold from point 2 until point 3. A light press walks; pushing
all the way down sprints, and easing off a little stops sprinting while you
keep walking.

**Storage:** each of the four keys has a keycode and a 10-bit timeline.
Bit `3p` = "down at point p+1", bit `3p+1` = "still down on the way to the next
point", bit `3p+2` = "stays down through the next point". Bit 8 is never used.
The Rust type `DksBinding` converts between this and the tap/hold form.

## Hold/Click (MT)

The web driver calls this "Hold/Click (MT) Key Magnetic Axis Advanced Keys".

**What it does:** a short press sends one key, holding sends another.

**Example:** `Caps Lock` that sends `Esc` on a tap and `Left Ctrl` when held.

- **Tap key** and **hold key:** basic keys only (letters, numbers, modifiers,
  F-keys and so on). The web driver drops anything else.
- **Hold time:** how long you must hold before it counts as a hold.
  10 to 1000 ms, in steps of 10. Default 10 ms.

A tap is sent a little later than a normal key press, because the keyboard has
to wait to see whether you are holding. Turning on rapid trigger for that key
and using a short release distance helps, but it will still be slower than a
plain key. Do not use MT on keys where every millisecond counts.

## Toggle (TGL)

The web driver calls this "Toggle Switch (TGL)".

**What it does:** a short press latches the key down. The next short press
lets it go. Holding the key works like a normal key.

**Example:** put TGL on `Left Shift` for games where you walk or crouch for
long stretches, so you do not have to keep holding it.

- **Key:** any key.
- The web driver always stores a 200 ms timer with it. You cannot change it.

## Rappy Snappy (RS)

**What it does:** you pick two keys. When both are pressed, only the one
pressed **deeper** counts. As soon as the other one goes deeper, it takes
over.

**Example:** `A` and `D` for strafing. Hold `A`, then push `D` further down:
`D` takes over at once. Let `D` up and `A` comes back.

Settings for the pair:

- **Key 1 and key 2:** must be different keys.
- **Trigger travel:** how far down the pair must be pressed to count.
  0.10 to 3.50 mm, step 0.02 mm. If you leave the slider alone, the web driver
  uses your current global actuation point.
- **Quick trigger:** turns rapid trigger on for both keys of the pair.
- **Follow global:** the web driver always sets this to on for new pairs and
  shows no switch for it. Its exact effect is not documented.

## SOCD

The web driver calls this "Sappy Tnappy (SOCD)". It is SOCD (Simultaneous
Opposing Cardinal Directions) handling.

**What it does:** you pick two keys, usually opposite directions like `A` and
`D`. You choose what happens when both are down:

| Mode | When both keys are down |
|---|---|
| Last input priority | The key you pressed last wins. |
| Absolute key 1 priority | Key 1 always wins. |
| Absolute key 2 priority | Key 2 always wins. |
| Neutral | Neither key is sent. |

The other settings (keys, trigger travel, quick trigger) work like RS. You
must pick a mode before saving. The web driver notes that you cannot change
the mode after saving; delete the pair and add it again instead.

Check the rules of the game you play. Some games and tournaments do not allow
SOCD or "snap tap" style key handling.

The firmware also knows a seventh mode, **OKS** (one key fires when the other
is released). The web driver does not offer it on this keyboard, so `madctl`
refuses to write it.

## Keyboard switches

These are in **Performance > Performance** in the web driver. All four are
stored together in one packet. The web driver reads all of them, changes one
and writes all of them back.

| Switch | What it does | Default |
|---|---|---|
| Swap WASD | `W A S D` and the arrow keys swap places. | Off |
| Mac mode | The base layer becomes "Mac Base" (layer 2): Win and Alt swap, F1 to F12 become media keys, and Fn + F1 to F12 gives normal F-keys. | Off |
| Win lock | The Windows key does nothing, so you cannot tab out of a game by accident. | Off |
| 6-key rollover | Off = every key can be held at once (NKRO). On = at most 6 keys at once, for old BIOS screens or KVM switches that do not understand NKRO. | Off (NKRO) |

The firmware stores NKRO the other way round: `nkro = 1` means "all keys". The
web driver flips it for display.

There is a fifth byte, `rgbArea`. The lighting page reads it and greys out the
key lighting controls when it is 1. The web driver never changes it; it
writes back whatever it read. `madctl` does the same.

When you change one of these with the Fn key shortcuts on the keyboard, the
keyboard sends an unrequested report `02 96 14 <type>` (2 = WASD, 3 = Mac,
4 = Win lock, 5 = NKRO, 1 = layer). The web driver then reads the switches
again.

"False touch prevention" and "Competitive mode" on the same page are separate
settings; see the performance guide.

## Profiles

The keyboard holds **one** set of settings. The "profiles" in the web driver
are copies saved in your browser. Switching profile there writes every setting
back to the keyboard. `madctl backup` and `madctl restore` do the same job with
a file.

## Other Settings

- **Restore default key:** puts every key on every layer back to its factory
  keycode. This also takes every DKS, MT and TGL off its key. RS and SOCD
  pairs, actuation, rapid trigger and lighting stay as they are. The web
  driver waits 3 seconds afterwards.
- **Restore factory settings:** wipes everything. Blocked in `madctl`.
- **Firmware update:** blocked in `madctl`.
- **Skin:** only changes the keyboard picture in the web driver. Nothing is
  sent to the keyboard.

## Packet table

All requests are 32 bytes, padded with zeros. Numbers are hex. "Safe read"
means a pure read that the web driver also sends when it opens the keyboard.

| Direction | Bytes | Meaning |
|---|---|---|
| Host to keyboard | `12 HH LL 1C` | Read keymap, 28 bytes from offset `HHLL`. 20 packets cover 4 layers x 5 x 14. Safe read. |
| Keyboard to host | `12 HH LL 1C` + 14 keycodes | Keycodes are 2 bytes each, big-endian, from byte 4. |
| Host to keyboard | `05 LY RR CC KH KL` | Put keycode `KHKL` on layer `LY`, row `RR`, column `CC`. |
| Host to keyboard | `02 96 0F 00 00 01 SS` | Read DKS slot `SS` (0 to 13). Safe read; the web driver only reads slots the keymap uses. |
| Keyboard to host | `02 96 0F 00 00 01 SS` + 4 x `T1 T2 KH KL` | From byte 7: per key, 10-bit timeline `T1T2` then keycode `KHKL`. |
| Host to keyboard | `03 96 0F 00 00 03 SS` + 4 x `T1 T2 KH KL` | Write DKS slot `SS`. Then write keycode `7E 05+SS` to the key. |
| Host to keyboard | `FE 0D 01 II` | Read tap-dance slot `II`. Safe read; only slots the keymap uses. |
| Keyboard to host | `FE 0D 01 II TH TL HH HL MH ML` | Tap keycode, hold keycode, timer in ms. All big-endian. |
| Host to keyboard | `FE 0D 02 II TH TL HH HL MH ML` | Write tap-dance slot. MT: slot 00 to 13, tap/hold basic keys, timer 10 to 1000 ms. TGL: slot 14 and up, hold 0000, timer 00C8 (200 ms). Then write keycode `57 II` to the key. |
| Host to keyboard | `02 96 20 00 00 01 SS 00 SS` | Read RS/SOCD pair slot `SS` (0 to 13). Safe read; the web driver reads all 20. |
| Keyboard to host | `02 96 20 00 00 01 SS MD ID TH TL GS RT R1 C1 R2 C2 LY` | Mode, id, travel in 0.01 mm (big-endian), follow global, quick trigger, key 1 row/col, key 2 row/col, layer. |
| Host to keyboard | `03 96 20 00 00 03 SS MD SS TH TL GS RT R1 C1 R2 C2 LY` | Write pair slot. Mode: 0 none, 1 RS, 2 last input, 3 key 1 wins, 4 key 2 wins, 5 neutral (6 OKS, not offered). Id byte = slot. Layer always 0. Delete = mode 0 and all other fields 0. |
| Host to keyboard | `02 96 11` | Read switches. Safe read. |
| Keyboard to host | `02 96 11 RA WS MC WL NK` | rgbArea, WASD swap, Mac mode, Win lock, NKRO (1 = all keys). |
| Host to keyboard | `03 96 11 RA WS MC WL NK` | Write all five switches. |
| Host to keyboard | `02 96 13` | Read active base layer. Safe read. |
| Keyboard to host | `02 96 13 MK` | Bit mask: 01 or 02 = Windows layers, 04 or 08 = Mac layers. |
| Keyboard to host | `02 96 14 TY` | Sent by the keyboard on its own when a switch changes from the keyboard. |
| Host to keyboard | `06` | Restore default keymap on all layers. Wait 3 s. |
| Host to keyboard | `03 96 15` | Restore factory settings. **Blocked.** |
| Host to keyboard | `xx 98 ...` | Firmware update channel. **Blocked.** |
| Host to keyboard | `0A`, `0B` | VIA EEPROM reset and bootloader jump. **Blocked.** |

No advanced-key write needs a start or save command, and the web driver adds
no delay between these packets.
