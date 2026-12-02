# Performance and calibration

This page covers the web app's **Performance** tab on the MAD60 HE V2:
the actuation point, Rapid Trigger, the deadzone, calibration, and the two
performance switches (False touch prevention and Competitive mode).

Everything here was taken from the official web driver (hub.f.gg), which
drives this keyboard with its "DuckBread" code. Where the web app's English is
wrong, this page uses the plain name and gives the web app's label in quotes.

## How a hall-effect key turns into a key press

1. **Sensor.** Under each switch sits a magnetic (hall) sensor. The magnet in
   the switch stem moves closer as you press, and the sensor gives a raw
   number (the "ADC" value). That number means nothing on its own: every
   switch and sensor is a little different.
2. **Calibration.** The keyboard stores, per key, the raw number at rest and at
   the bottom. With those two points it can turn any raw number into a depth.
   If a key is badly calibrated, every setting below is off for that key.
3. **Millimetres.** Using the switch type (which tells it the total travel and
   the curve of that switch), the firmware turns the raw number into a depth in
   0.01 mm steps. The rest of the keyboard only works with this depth.
4. **Deadzones.** A small band right under the rest position and a small band
   right above the bottom are ignored. This stops tiny wobbles from counting.
5. **Actuation or Rapid Trigger.** With Rapid Trigger off, the key is down
   once the depth passes your actuation point and up once it comes back above
   it. With Rapid Trigger on, the key still first fires at the actuation point,
   but after that it lets go as soon as you lift by the release distance, and
   fires again as soon as you push down by the press distance, wherever the key
   is in its travel.

## Limits the web app uses

The web app takes every limit from the keyboard's default switch type
(type 4, "万磁" / Wanci, 3.5 mm travel). It does not look at the per-key switch
type, and on this model the firmware version does not change any limit.

| | Competitive mode off | Competitive mode on |
|---|---|---|
| Actuation range | 0.10 to 3.50 mm | 0.10 to 3.50 mm |
| Actuation step | 0.02 mm | 0.01 mm |
| Rapid Trigger range | 0.02 to 3.50 mm | 0.01 to 3.50 mm |
| Rapid Trigger step | 0.01 mm | 0.01 mm |
| Deadzone range | 0.00 to 1.00 mm | 0.00 to 1.00 mm |
| Deadzone step | 0.02 mm | 0.02 mm |

The RT slider goes to 3.51 mm, but the web app cuts every value down to
3.50 mm before sending it. `madctl` refuses values outside these ranges or off
the step instead of cutting them.

Other switch types the firmware knows (only matters if you swap switches):

| Type | Switch | Max actuation | Max RT |
|---|---|---|---|
| 3 | 磁玉 (Ciyu) | 3.40 mm | 3.40 mm |
| 4 | 万磁 (Wanci), stock | 3.50 mm | 3.50 mm |
| 5 | 禾金磁珀 (Hejin Magnetic Amber) | 4.00 mm | 4.00 mm |
| 6 | 禾金磁珀 PRO | 3.50 mm | 3.50 mm |
| 7 | TTC eSports | 3.40 mm | 3.40 mm |
| 8 | Huano Omega | 3.50 mm | 3.50 mm |
| 9 | Kailh magnetic | 3.40 mm | 3.40 mm |
| 10 | Hejin low-profile | 3.30 mm | 3.30 mm |
| 11 | Gateron low-profile | 3.30 mm | 3.30 mm |

Values read from this keyboard's first backup
(`backups/factory-2026-11-30.json`): most keys 1.50 mm actuation, Rapid
Trigger on at 0.50 / 0.50 mm, deadzone 0.10 / 0.10 mm. The web driver itself
does not list factory values.

## Actuation point ("Trigger Travel")

How deep you have to press before the key counts. Lower means faster
response, but resting fingers and light brushes are more likely to fire keys.
Gamers often run movement keys at 0.3 to 1.0 mm and leave typing keys near
1.5 to 2.0 mm.

- Range 0.10 to 3.50 mm, step 0.02 mm (0.01 mm with Competitive mode on).
- Set per key. The web app always rewrites all 70 positions at once.

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `02 96 0D 00 00 OO OO NN` | read actuation, offset OO OO (big-endian), NN keys (web app: 12 per request) |
| from keyboard | `02 96 0D 00 00 OO OO NN` then 2 bytes per key from byte 8 | each key: depth in 0.01 mm, big-endian |
| to keyboard | `03 96 0D 00 00 OO OO 0B FF` + 22 data bytes | write 11 keys; FF = 1 on the first packet (erase), 2 on the last (save), 0 otherwise |
| (pause) | 200 ms | after the first and after the last packet |
| to keyboard | `02 96 03 RR CC` | read one key (row, column); reply depth at bytes 5-6 |
| to keyboard | `03 96 03 RR CC HH LL` | write one key (the web app does not use this) |

## Rapid Trigger ("Fast trigger mode (RT)")

With Rapid Trigger on, a key resets as soon as you start lifting it and fires
again as soon as you push it back down, instead of waiting to cross the
actuation point. It helps with fast taps and counter-strafing.

- **On/off**, per key.
- **Press distance** (web app: "Rapid trigger travel"): how far a released key
  must go back down to fire again.
- **Release distance** (web app: "Quickly reset your travel"): how far a
  pressed key must come up to let go.
- Range 0.02 to 3.50 mm (0.01 mm with Competitive mode on), step 0.01 mm.
  Very small values can fire from finger tremor. Start around 0.20 to 0.30 mm
  and lower it until it misbehaves, then go back up a step.

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `02 96 0E 00 00 OO OO NN` | read RT, NN keys (web app: 4 per request) |
| from keyboard | header, then 5 bytes per key from byte 8 | `on`, release (u16, 0.01 mm), press (u16, 0.01 mm) |
| to keyboard | `03 96 0E 00 00 OO OO 04 FF` + 20 data bytes | write 4 keys; FF as for actuation |
| (pause) | 200 ms | after the first and after the last packet |
| to keyboard | `02 96 07 RR CC` | read one key; reply `on` @5, release @6-7, press @8-9 |
| to keyboard | `03 96 07 RR CC ON RH RL PH PL` | write one key (the web app does not use this) |

## Deadzone ("Advanced Settings")

The **Advanced Settings** button in the RT panel opens only the deadzone
dialog. It does not hold any other Rapid Trigger option.

- **Top deadzone** (web app: "Press (trigger)"): the first part of the travel,
  right under the rest position, that is ignored. Raise it if keys fire from
  desk bumps or resting fingers.
- **Bottom deadzone** (web app: "Lift (reset)"): the last part of the travel,
  just above the bottom, that is ignored. Raise it if a key held at the bottom
  flickers off and on with Rapid Trigger.
- Range 0.00 to 1.00 mm, step 0.02 mm. Same for all keys. At 0.00 mm the
  web app warns that small shakes can be read as presses or releases.

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `02 96 0B` | read deadzone |
| from keyboard | `02 96 0B TH TL BH BL` | top (bytes 3-4) and bottom (bytes 5-6), 0.01 mm |
| to keyboard | `03 96 0B TH TL BH BL` | write both |

## False touch prevention

The web app's "False touch prevention mode" (in the Performance sub-tab of the
Performance tab). Turn it on if keys fire from desk vibration with very low
settings, or if switch wobble (up to about 0.1 mm) causes stray presses or
releases near the bottom. The firmware then evens out readings near the
bottom of the press. Off or on. No firmware gate on this keyboard.

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `02 96 1D` | read |
| from keyboard | `02 96 1D VV` | VV = 0 off, 1 on |
| to keyboard | `03 96 1D VV` | write; takes effect at once |

## Competitive mode

Switches the firmware to its high-performance mode. While it is on, the web
app lets you set Rapid Trigger down to 0.01 mm and the actuation point in
0.01 mm steps. The web app warns that at these settings any small shake may
register. Off or on.

Where the web app shows it: only when the keyboard's title is not
"MAD60 HE", "MAD68 HE" or "MAD 60 HE". This keyboard reports "MAD60 HE V2",
so it is shown. There is no firmware-version check for it on this model.

Turning it off does not change stored values. `madctl` refuses to turn it off
while any key has Rapid Trigger below 0.02 mm, so you never end up with values
the normal limits do not allow.

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `02 96 1E` | read |
| from keyboard | `02 96 1E VV` | VV = 0 off, 1 on |
| to keyboard | `03 96 1E VV` | write; takes effect at once |

## Calibration

Calibration teaches the keyboard where each key rests and where it bottoms
out. Do it after swapping switches, after changing the switch type, or if a
key fires too early, too late, or not at all.

1. Start calibration.
2. Press every key slowly all the way down, hold it for about a second, let go.
   Do this 2 to 3 times per key.
3. Keys turn "done" once the keyboard has what it needs (green in the web app).
4. Finish. The keyboard saves the result.

While calibration runs, the web app reads the live values every 150 ms. When
you finish, it waits 500 ms and then reads which keys are calibrated.

| Direction | Bytes | Meaning |
|---|---|---|
| to keyboard | `03 96 18` | start calibration |
| to keyboard | `02 96 1C 00 00 OO OO 04` | read live data, 4 keys per request |
| from keyboard | header, then 5 bytes per key from byte 8 | raw sensor (u16), depth (u16, 0.01 mm), done flag |
| to keyboard | `03 96 19` | finish and save; wait 500 ms |
| to keyboard | `02 96 1F 00 00 OO OO 18` | read calibrated flags, 24 keys per request |
| from keyboard | header, then 1 byte per key from byte 8 | non-zero = key is calibrated |

## Reports the keyboard sends by itself

When you change a setting with an Fn shortcut on the keyboard, it sends
`02 96 14 TT` without being asked. TT: 1 default layer, 2 WASD/arrow swap,
3 Mac mode, 4 Windows-key lock, 5 rollover mode. None of these are
performance settings. There is no live sensor stream on this keyboard; live
depth only comes from asking (`02 96 1C`).

| Direction | Bytes | Meaning |
|---|---|---|
| from keyboard | `02 96 14 TT` | a setting changed on the keyboard; TT as above |

## What the web app reads when it opens

These are plain reads with no side effects. The web app sends them every time
it loads the keyboard, so they are safe to send.

| Request | What it reads |
|---|---|
| `02 96 00` | HE protocol version (bytes 5-6, e.g. 1.01) |
| `02 96 0D 00 00 OO OO 0C` | actuation, 12 keys at a time |
| `02 96 0E 00 00 OO OO 04` | Rapid Trigger, 4 keys at a time |
| `02 96 10 00 00 04 OO OO 17` | switch types, 23 keys at a time |
| `02 96 0B` | deadzone |
| `02 96 1D` | False touch prevention |
| `02 96 1E` | Competitive mode |

The calibration reads (`02 96 1C`, `02 96 1F`) also change nothing, but the
web app only sends them on the Calibration tab.

Not safe even though it starts with `02` (read): `02 96 10 00 00 01` opens a
switch-type editing session.

## Things in the web driver that do not apply to this keyboard

- **AI Match** (`0x25`), **physical keys switch** (`0x22`), **travel info**
  (`0x24`), deadzone in 0.001 mm, and the "Competitive mode" variant with a
  firmware check (only "FGG MIX 68 HE", firmware 1.00 or newer) belong to a
  different keyboard family in the same web app.
- The "DebugInfo" and "SynchronousInfo" reports (IDs `0xA0`/`0xA1`) belong to
  yet another keyboard family.
- Sub-commands `0x09`, `0x0A`, `0x16`, `0x17` (real-time sensor reads) are
  named in the web driver but never sent. Their layout is unknown.
- `0x08` (old "axle calibrate") is not used by this keyboard's page.

## Blocked

`madctl` never sends these as normal commands:

| Bytes | What it does |
|---|---|
| `03 96 15 ...` | factory reset of all settings |
| `.. 98 ...` | firmware update channel |
| `0A` | VIA EEPROM reset |
| `0B` | jump to bootloader |
