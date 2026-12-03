# Lighting

This covers the **Lighting Setting** tab of the official web app: the backlight
effect, its colour, brightness and speed, and the per-key colours you can paint
in the Custom effect.

Everything here was taken from what the official web app sends to the
MAD60 HE V2. Nothing on this page has been checked by watching the keyboard yet.

## The basics

The backlight has one active **effect** at a time. Each effect uses some of these
settings:

| Setting | What it does | Range | Shown in the web app as |
|---|---|---|---|
| Effect | Which light show runs | 21 effects, list below | Mode buttons |
| Brightness | How bright the LEDs are | 1-200 | 1-100 % (value ÷ 2, rounded up) |
| Speed | How fast the effect moves | 1-255, higher is faster | 1-100 % (value ÷ 2.55, rounded up) |
| Colour | The main colour | any RGB colour | Colour wheel and hex box |

There is no factory default in the web app; it just shows whatever the keyboard
reports. Read your keyboard first if you want to go back to what you had.

**Brightness warning.** The web app shows a warning at 60 % (raw 119) and above:
"Brightness above 60 % can cause unstable behaviour such as missed key presses.
Set it with care." The web app does not say why. If you use short actuation
points or rapid trigger, staying below 60 % is the cautious choice.

These settings are kept by the keyboard by itself. The web app sends no separate
"save" for them.

## Effects

The web app offers these 21 effects. The number is what the keyboard stores.

The descriptions are worked out, not observed: the effect numbers match the
standard QMK RGB Matrix effect list one for one (2 = solid colour,
3 = "alphas and mods", 13 = full rainbow cycle, 30 = digital rain, and so on),
so each description is what that QMK effect does.

| # | Web app name | Chinese name | Clearer name | What it looks like | Colour | Speed |
|---|---|---|---|---|---|---|
| 0 | Close | 关闭 | Off | All lights off. | - | - |
| 1 | Customization | 自定义 | Custom | Each key shows the colour you painted on it. | yes | - |
| 2 | Monochromatic Constant Brightness | 单色常亮 | Solid colour | Every key lit in one steady colour. | yes | - |
| 3 | Focus | 专注 | Focus | Letter keys in your colour, modifier keys in a slightly different colour. | yes | - |
| 4 | Rainbow static decreasing up and down | 彩虹静态上下递减 | Rainbow, top to bottom | A rainbow that does not move, running from the top row down, starting at your colour. | yes | - |
| 5 | Rainbow static decreasing left and right | 彩虹静态左右递减 | Rainbow, left to right | Same, running from left to right. | yes | - |
| 6 | Monochromatic Breathing | 单色呼吸 | Breathing | The whole board fades in and out in one colour. | yes | yes |
| 7 | Ribbon fluttering1 | 彩带飘动1 | Pale band sweep | A band that fades your colour toward white sweeps left to right. | yes | yes |
| 8 | Ribbon fluttering2 | 彩带飘动2 | Bright band sweep | A bright band of your colour sweeps left to right over a dim board. | yes | yes |
| 9 | Rotating Belt1 | 旋转飘带1 | Spinning band | A pale band spins around the centre like a clock hand. | yes | yes |
| 11 | Rotating Belt2 | 旋转飘带2 | Spinning spiral | A pale spiral spins outward from the centre. | yes | yes |
| 13 | Spectrum Cycle | 光谱循环 | Rainbow cycle | All keys change colour together through the rainbow. | - | yes |
| 19 | Colorful Swirls1 | 彩色漩涡1 | Rainbow wheel | A rainbow wheel spins around the centre of the board. | - | yes |
| 23 | Colorful Swirls2 | 彩色漩涡2 | Two rainbow wheels | Two rainbow wheels spin, one on each half. | - | yes |
| 25 | Christmas | 圣诞 | Fairy lights | Random keys light up in random colours. | - | - |
| 26 | Spectrum Breathing | 光谱呼吸 | Hue breathing | The whole board slowly drifts to nearby colours and back. | yes | yes |
| 28 | Spectrum Floating | 光谱飘动 | Hue wave | Waves of colours close to yours roll across the board. | yes | yes |
| 30 | Digital Rain | 数字雨 | Digital rain | Green drops fall down the columns, like the Matrix titles. | - | - |
| 31 | Monochromatic Lighting Up | 单点亮 | Light on press | The board stays dark; each key you press lights up and fades. | yes | yes |
| 36 | Crucifix | 十字架 | Cross on press | Pressing a key sends light along its row and column. | yes | yes |
| 39 | Fingertip Rainbow | 指尖彩虹 | Rainbow ripple | A rainbow ripple spreads out from each key you press. | - | yes |

Every effect except Off has a brightness slider. Numbers that are missing
(10, 12, 14 and so on) may still exist in the firmware, but the web app never
sends them, so `madctl` refuses them too.

> [!NOTE]
> Tested 2026-12-01: effect, brightness, speed and main colour are saved by the
> keyboard on its own. A colour change made by madctl was still there after
> unplugging, with no save command sent.
>
> **Why colours read back darker (HSV + CIE 1931 curve):** Stock firmware HE
> 1.01 (`0x0801C156` / `0x0801BF8E`) does not store raw RGB bytes for global
> lighting (`0x07 0x41`). On write it converts RGB to integer QMK HSV, discards
> the colour's own value channel, and stores `(H, S, min(brightness, 200))`. On
> read-back (`0x08 0x41`) it converts `(H, S, V)` back to RGB through QMK's
> 256-entry `CIE1931_CURVE` (`0x08022650`), so white `#ffffff` at 59 %
> brightness (`raw 117`, `CIE1931[117] = 0x27`) reads back as `#272727` (and
> `#d91ad9` reads back as `#270426`). Setting `Off` (`0x00`) disables the RGB
> matrix before calling `rgb_matrix_sethsv`, so colour and brightness stay
> unchanged while off. Custom per-key colours (`0x07 0x42` / `0x08 0x45`) store
> each key's own `(H, S, V)` and also pass `V` through `CIE1931_CURVE` on read.

## Custom per-key colours

Pick effect 1 (Custom) and you can give every key its own colour.

- Colours are plain red, green, blue values from 0 to 255 each.
- The keyboard is a grid of 5 rows by 14 columns. Row 0 is the number row,
  column 0 is the left edge. A few grid spots have no key
  (2,12 · 3,0 · 3,2 · 4,3 · 4,4 · 4,5 · 4,7 · 4,8 · 4,13); their colours are
  stored but nothing lights.
- New colours show right away, but the web app has a separate **Save** button
  ("Save customized light effect"). Until you save, treat the change as
  temporary: it may be lost when you unplug the keyboard.
- When you change the colour in Custom mode, the web app also writes that
  colour as the main colour.
- The web app always rewrites the whole board (10 packets) when you change any
  key. The keyboard also accepts a single-key write; the web app's driver has it
  but the page never uses it.

## Lighting from the keyboard: Light Effect keys

In **Change Key Setting → Light Effect** you can put these on any key (usually
on an Fn layer):

| Keycode | Web app label | What it does |
|---|---|---|
| 0x7820 | RGB Toggle | Backlight on or off |
| 0x7821 | RGB Mode + | Next effect |
| 0x7822 | RGB Mode - | Previous effect |
| 0x7823 | Hue + | Move the colour one step around the colour wheel |
| 0x7824 | Hue - | Move the colour one step back |
| 0x7827 | Bright + | Brighter |
| 0x7828 | Bright - | Dimmer |
| 0x7829 | Effect + | Faster effect |
| 0x782A | Effect - | Slower effect |

The web app does not refresh its Lighting page when you use these keys. Reload
it to see the new values. The "Side Light" keys in the same menu are only
offered for the NANO 68 and are not available on this keyboard.

## Things this keyboard does not have

- **Box light (case or side light).** Some MADLIONS boards have a second light
  zone with its own mode, brightness, speed and colour. The web app shows a
  "Back lamp / Box lamp" switch for those models only (MAD LIGHT 60HE/68HE,
  NANO68 (LL), NANO68 Pro (LL), MAD SMART). The MAD60 HE V2 has no box light.
  The web app still reads the box-light block when it loads, so `madctl` can
  read it too, but it will not write it.
- **Sleep timer, light direction, separate light save.** The web app has packet
  types for these, but they belong to other keyboard families. The driver for
  this keyboard never uses them.

## Lighting lock

The keyboard reports a flag called `rgbArea` with its other feature switches.
When it is 1, the web app greys out the whole Lighting page. The Lighting page
never changes this flag and its exact meaning is not known. `madctl` can read
it so you can tell why lighting changes might be ignored.

## Version and model checks

- No firmware version check guards any lighting feature.
- The effect list comes from the web app's table for the model title
  "MAD60 HE V2".
- The 200 brightness cap comes from a second table keyed by the full name.
  "MAD60 HE V2 Ultra" is not listed, so the default (200) applies. (Some other
  MAD 60/68 models get 210.)
- The box-light switch appears only when the model's table entry lists box-light
  effects. For "MAD60 HE V2" it does not.

## Packet table

All requests and replies are 32 bytes, zero-padded. Colours are three bytes in
the order R, G, B. The reply to a write echoes the request.

The effect and per-key colour packets use VIA command bytes 0x07 and 0x08 with a
channel byte, not the vendor 0x96 channel.

| Direction | Bytes | Meaning | Web app sends it on load? |
|---|---|---|---|
| Read effect | `08 41` | Ask for the backlight settings | Yes (safe read) |
| Reply | `08 41 EE xx SS RR GG BB LL` | EE effect, xx unused, SS speed, RR GG BB colour, LL brightness | |
| Write effect | `07 41 EE 00 SS RR GG BB LL` | Set effect, speed, colour, brightness. Byte 3 is always 0 | No |
| Read key colours | `08 45 RW CL 08` | Row RW, start column CL (0 or 8), 8 keys | Yes, 10 times: rows 0-4, columns 0 and 8 (safe read) |
| Reply | `08 45 RW CL NN` + NN × `RR GG BB` | NN colours from byte 5. The second packet of each row covers columns 8-15; 14 and 15 do not exist | |
| Write key colours | `07 42 RW CL 08` + 8 × `RR GG BB` | 8 keys from column CL. Count is always 8; the second packet has 6 real colours then zeros | No |
| Write one key | `07 42 RW CL 01 RR GG BB` | One key. In the driver, but the page never uses it | No |
| Save key colours | `03 96 12` | Store the custom colours. Wait 100 ms (driver) plus 500 ms (page) | No |
| Read box light | `02 96 21` | Box-light block | Yes (safe read, means nothing on this model) |
| Reply | `02 96 21 MM CF BR SP RR GG BB` | MM mode (0 off, 1 wave, 2 rainbow cycle, 3 solid, 4 breathing), CF rainbow flag, BR brightness 0-160, SP speed 0-40 | |
| Write box light | `03 96 21 MM CF BR SP RR GG BB` | Never sent for this model. Blocked in `madctl` | No |
| Read feature flags | `02 96 11` | Feature block | Yes (safe read) |
| Reply | `02 96 11 AR ...` | AR = `rgbArea`; 1 means the web app greys out the Lighting page | |

When the web app applies a saved profile it writes the effect block, then all
key colours, then the save command, with 50 ms between steps.

---

## LeiifaMLv2 Firmware: Layered RGB Engine & Smart Indicators

When running **LeiifaMLv2** (`373B:1123`) instead of Stock (HE 1.01),
the single-effect QMK RGB matrix is replaced by a hardware-accelerated **Layered
RGB Engine** driving the `AW20216S` over `SPI3` DMA (`DMA1_CHANNEL2`, low
priority so Hall-effect scanning always wins):

- **Base Layer:** `Off`, `Solid`, `Gradient`, or lossless **24-bit Per-Key Paint**
  (stored as raw RGB without Stock HE 1.01's HSV/CIE read-back darkening).
- **4 Stackable Effect Layers:** Combine up to 4 independent effects (direction,
  width, speed, opacity, blend mode) including **Live Rapid Trigger Depth Glow**.
- **Rail-Stability Cap:** Soft 70 % default master brightness cap with an
  explicit 100 % unlock toggle, plus **Real Tachyon Mode** (halts dynamic
  effects for `0 Hz` background `SPI3` bus traffic).
- **Wear-Leveled Persistence:** Debounced flash writes to `"RGB2"`
  (`252 B` at `RGB_WL_ADDR = WL_VIRTUAL_SIZE - 512`).

### LeiifaMLv2 v2.09+: Caps Lock & Fn Layer RGB Indicators

**LeiifaMLv2** (`v2.09+`, including `v2.10`) adds configurable, event-driven indicator overlays
rendered in `render_frame()` after Base + Effect layers and before master
brightness + gamma (so `Lights Out` / brightness `0` is always respected):

| Feature | Behavior |
|---|---|
| **Caps Lock Indicator** | Tracks the real USB HID keyboard Output Report (`host_kb_leds & 0x02`). Lights every Layer-0 key bound to `KC_CAPS_LOCK` (fallback: physical key `28`) in `caps_color` (default `#FFFFFF`) whenever Layer 0 is active or that key is unmapped on the active Fn layer. |
| **Fn Layer Highlights** | Whenever `active_layer` is `1`, `2`, or `3`, highlights all keys mapped on that layer (keycode `!= KC_NO / KC_TRANSPARENT / SP_BOOT` or holding an Advanced Key) plus the Layer-0 `MO(active_layer)` trigger key in `fn_layer_color[active_layer - 1]`. |
| **Single Layer Color vs. Smart Groups** | In **Single Layer Color** mode (`RGB_IND_FN_SMART_GROUPS = 0`), every mapped key uses the active layer's colour (`Fn 1` `#00D4FF`, `Fn 2` `#C084FC`, `Fn 3` `#34D399`). In **Automatic Smart Groups** mode (`RGB_IND_FN_SMART_GROUPS = 1`), mapped keys are automatically colour-coded by function: **Nav / Arrows** (`#FFC400`), **F-Keys F1–F24** (`#38BDF8`), **Media / System / Mouse** (`#34D399`), and **Profiles / Layer Lock / Key Lock / MO** (`#C084FC`), falling back to the layer colour for other bindings. |
| **Active Profile Highlight** | When `RGB_IND_ACTIVE_PROFILE` is enabled, any profile-select key (`SP_PF_MIN..SP_PF_MAX`) matching `current_profile` lights in crisp white (`#FFFFFF`) so you can see which profile (`P1–P4`) is active while holding `Fn`. |
| **Dim Unmapped Keys** | When `RGB_IND_FN_DIM_UNMAPPED` is enabled, unmapped keys on the active Fn layer are dimmed to `1/8` brightness (`>> 3`) so active shortcuts stand out immediately. |
| **Tachyon-Safe Event-Driven Updates** | In Real Tachyon Mode, `has_dynamic_layers()` remains `false` (no 60 FPS polling, `0 Hz` idle `SPI3` traffic, zero scan jitter). Indicator overlays redraw **only** when `rgb_notify_host_leds()` or `rgb_notify_layer_change()` observes an actual visual state change, and can be disabled entirely in Tachyon Mode by clearing `RGB_IND_SHOW_IN_TACHYON`. |

#### v2.09 Raw HID & Flash Contract

- **Commands:** `0xEA` (`COMMAND_RGB_GET_INDICATORS`) and `0xEB` (`COMMAND_RGB_SET_INDICATORS`) on the `LeiifaMLv2` Raw HID interface (`373B:1123`). Older LeiifaMLv2 builds (`< v2.09`) return `CMD_UNKNOWN`, which `Leiifa60 HE` handles gracefully without errors.
- **Payload (`rgb_indicators_t`, 26 bytes packed):** `flags (1 B)` · `reserved (1 B, 0)` · `caps_color (3 B)` · `fn_layer_color[3] (9 B)` · `group_nav_color (3 B)` · `group_fkey_color (3 B)` · `group_media_color (3 B)` · `group_sys_color (3 B)`. Default `flags = 0x3F` (all 6 bits enabled).
- **Flash Record (`"IND1"`):** Stored separately from `"RGB2"` in a 36-byte, 4-byte-aligned wear-leveled record (`magic 0x494E4431` + `crc32` + `rgb_indicators_t` + `pad[2]`) at `RGB_IND_WL_ADDR = RGB_WL_ADDR + 256`, preserving 100 % backwards compatibility with existing `"RGB2"` settings.
- **Desktop Studio & Backups:** Configured under **Lighting → Indicators** in `Leiifa60 HE` with live 60 % keyboard preview (click `Caps Lock`, `Fn 1–3`, or any Smart Group chip to preview against your real keymap), full Undo/Redo + Save Review diffing, and optional `rgb_indicators` serialization in `LibhmkBackup` JSON files.
