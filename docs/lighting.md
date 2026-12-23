# Lighting

This guide explains how RGB lighting works on the MAD60 HE V2 under both LeiifaMLv2 and the factory Stock HE 1.01 firmware.

## LeiifaMLv2 layered RGB engine

When your MAD60 HE V2 runs LeiifaMLv2 under USB ID `373B:1123`, the firmware replaces the single-effect QMK backlight with a layered RGB engine. It drives the AW20216S LED controller over SPI3 using DMA channel `DMA1_CHANNEL2` at low priority so Hall-effect key scanning always takes priority over lighting traffic. DMA means direct memory transfer that moves LED data without stalling the main CPU.

- **Lossless base layer.** Pick Off, Solid, Gradient, or 24-bit per-key paint. LeiifaMLv2 stores raw RGB values without the HSV and CIE 1931 read-back darkening that occurs in Stock HE 1.01.
- **Four stackable effect layers.** Stack up to 4 independent effects with their own direction, width, speed, opacity, and blend mode, including live Rapid Trigger depth glow.
- **Rail-stability brightness cap.** LeiifaMLv2 defaults to a 70% master brightness cap to keep the 3.3 V power rail steady, with an explicit toggle to unlock 100% brightness.
- **Real Tachyon mode.** Enabling Tachyon mode halts dynamic effect animations so background SPI3 traffic drops to 0 Hz while keeping static base RGB lit for dark rooms. In LeiifaMLv2 v2.14+, turning on Tachyon mode also automatically activates Hyper-Tachyon priority key scanning (`12–21 kHz`) when enabled under Actuation, and powers down the AW20216S (`EN = LOW`, SPI3 clock gated) when brightness is 0 and Tachyon indicators are off.
- **Wear-leveled flash storage.** LeiifaMLv2 debounces saves and writes lighting data to the `"RGB2"` flash record, which uses 252 bytes at `RGB_WL_ADDR = WL_VIRTUAL_SIZE - 512`.

### Caps Lock and Fn layer indicators in LeiifaMLv2 v2.09 and newer

LeiifaMLv2 v2.09 and newer, including v2.14, draw event-driven indicator overlays inside `render_frame()`. The firmware applies these overlays after the base and effect layers and before master brightness and gamma, so turning brightness to 0 or enabling Lights Out keeps every LED off.

| Setting | Behavior |
| :--- | :--- |
| Caps Lock indicator | Tracks the USB HID keyboard output report `host_kb_leds & 0x02`. Every Layer 0 key bound to `KC_CAPS_LOCK`, or physical key 28 as fallback, lights in `caps_color` with default `#FFFFFF` while Layer 0 is active or that key is unmapped on the active Fn layer. |
| Fn layer highlights | While `active_layer` is 1, 2, or 3, every mapped key on that layer and the Layer 0 `MO(active_layer)` trigger key light in `fn_layer_color[active_layer - 1]`. Mapped keys exclude `KC_NO`, `KC_TRANSPARENT`, and `SP_BOOT`, and include any key holding an Advanced Key. |
| Single layer color versus Smart Groups | With `RGB_IND_FN_SMART_GROUPS = 0`, every mapped key uses the active layer color, defaulting to `#00D4FF` for Fn 1, `#C084FC` for Fn 2, and `#34D399` for Fn 3. With `RGB_IND_FN_SMART_GROUPS = 1`, mapped keys take colors by function: `#FFC400` for navigation and arrows, `#38BDF8` for F1 to F24, `#34D399` for media, system, and mouse, `#C084FC` for profiles, layer lock, key lock, and `MO` keys, and the layer color for all other bindings. |
| Active profile highlight | With `RGB_IND_ACTIVE_PROFILE` enabled, any profile key in `SP_PF_MIN..SP_PF_MAX` matching `current_profile` lights in white `#FFFFFF` so you can see whether P1, P2, P3, or P4 is active while holding Fn. |
| Dim unmapped keys | With `RGB_IND_FN_DIM_UNMAPPED` enabled, unmapped keys on the active Fn layer dim to 1/8 brightness using a right shift of 3 bits so active shortcuts stand out. |
| Tachyon-safe updates | In Real Tachyon mode, `has_dynamic_layers()` stays `false` with no 60 FPS polling, 0 Hz idle SPI3 traffic, and zero scan jitter. Indicators redraw only when `rgb_notify_host_leds()` or `rgb_notify_layer_change()` detects a visual state change. Clear `RGB_IND_SHOW_IN_TACHYON` to turn indicators off in Tachyon mode. |

### LeiifaMLv2 indicator protocol and flash format

- **Raw HID commands.** Command `0xEA`, `COMMAND_RGB_GET_INDICATORS`, and command `0xEB`, `COMMAND_RGB_SET_INDICATORS`, run on the LeiifaMLv2 Raw HID interface `373B:1123`. Firmware builds older than v2.09 return `CMD_UNKNOWN`, and Leiifa60 HE ignores that reply without raising an error.
- **Indicator payload.** The packed `rgb_indicators_t` struct is 26 bytes long. It holds 1 byte of `flags` with default `0x3F` enabling all 6 bits, 1 reserved byte set to 0, 3 bytes for `caps_color`, 9 bytes for `fn_layer_color[3]`, 3 bytes for `group_nav_color`, 3 bytes for `group_fkey_color`, 3 bytes for `group_media_color`, and 3 bytes for `group_sys_color`.
- **Flash record.** LeiifaMLv2 saves indicators separately from `"RGB2"` in a 36-byte, 4-byte-aligned wear-leveled `"IND1"` record at `RGB_IND_WL_ADDR = RGB_WL_ADDR + 256`. It stores magic `0x494E4431`, a `crc32` checksum, `rgb_indicators_t`, and 2 padding bytes so existing `"RGB2"` records remain compatible.
- **Configurator and backups.** Open **Lighting** and then **Indicators** in Leiifa60 HE or Leiifa60 HE Web to preview Caps Lock, Fn 1 to Fn 3, and Smart Group colors against your live keymap. Changes support Undo/Redo, Save Review diffing, and optional `rgb_indicators` export in `LibhmkBackup` JSON files.

---

## Stock HE 1.01 lighting in `hub.f.gg`

The sections below document the **Lighting Setting** tab in `hub.f.gg` for the factory Stock HE 1.01 firmware. We extracted the protocol behavior from `hub.f.gg` and confirmed persistence and color read-back on hardware on 2026-12-01.

Under Stock HE 1.01, the keyboard runs 1 global backlight effect at a time using these settings:

| Setting | What it controls | Raw range | Display in `hub.f.gg` |
| :--- | :--- | :--- | :--- |
| Effect | Which backlight pattern runs | 21 effects listed below | Mode buttons |
| Brightness | LED intensity | 1 to 200 | 1 to 100%, computed as raw value divided by 2, rounded up |
| Speed | Animation rate | 1 to 255, higher is faster | 1 to 100%, computed as raw value divided by 2.55, rounded up |
| Color | Primary RGB color | Any 24-bit RGB value | Color wheel and hex box |

The `hub.f.gg` app stores no factory default lighting values. It displays whatever the keyboard reports, so read and back up your keyboard before making changes.

**Brightness warning on Stock HE 1.01.** At 60% brightness, which is raw value 119, and above, `hub.f.gg` warns that high brightness may cause unstable behavior such as missed key presses. If you run short actuation points or Rapid Trigger on Stock HE 1.01, stay below 60% brightness.

Stock HE 1.01 saves global effect, brightness, speed, and color on its own without a separate save command. We verified on 2026-12-01 that a color written by `madctl` persisted across a USB unplug and reconnect.

### Stock HE 1.01 effects

Stock HE 1.01 exposes 21 effect numbers in `hub.f.gg`. These IDs match the standard QMK RGB Matrix effect list one for one, so each description reflects the corresponding QMK effect.

| ID | Name in `hub.f.gg` | Chinese name | Plain name | Appearance | Color | Speed |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| 0 | Close | 关闭 | Off | All LEDs off. | No | No |
| 1 | Customization | 自定义 | Custom | Each key displays its painted per-key color. | Yes | No |
| 2 | Monochromatic Constant Brightness | 单色常亮 | Solid color | Every key holds one steady color. | Yes | No |
| 3 | Focus | 专注 | Focus | Letter keys use your chosen color and modifier keys use a shifted hue. | Yes | No |
| 4 | Rainbow static decreasing up and down | 彩虹静态上下递减 | Rainbow, top to bottom | Static rainbow running down from the top row, starting at your color. | Yes | No |
| 5 | Rainbow static decreasing left and right | 彩虹静态左右递减 | Rainbow, left to right | Static rainbow running left to right, starting at your color. | Yes | No |
| 6 | Monochromatic Breathing | 单色呼吸 | Breathing | Whole board fades in and out in one color. | Yes | Yes |
| 7 | Ribbon fluttering1 | 彩带飘动1 | Pale band sweep | A pale band sweeps left to right across your color. | Yes | Yes |
| 8 | Ribbon fluttering2 | 彩带飘动2 | Bright band sweep | A bright band of your color sweeps left to right across a dim board. | Yes | Yes |
| 9 | Rotating Belt1 | 旋转飘带1 | Spinning band | A pale band rotates around the center like a clock hand. | Yes | Yes |
| 11 | Rotating Belt2 | 旋转飘带2 | Spinning spiral | A pale spiral rotates outward from the center. | Yes | Yes |
| 13 | Spectrum Cycle | 光谱循环 | Rainbow cycle | All keys cycle together through the rainbow. | No | Yes |
| 19 | Colorful Swirls1 | 彩色漩涡1 | Rainbow wheel | One rainbow wheel spins around the center of the board. | No | Yes |
| 23 | Colorful Swirls2 | 彩色漩涡2 | Two rainbow wheels | Two rainbow wheels spin, one on each half of the board. | No | Yes |
| 25 | Christmas | 圣诞 | Fairy lights | Random keys light in random colors. | No | No |
| 26 | Spectrum Breathing | 光谱呼吸 | Hue breathing | The board drifts toward nearby hues and returns. | Yes | Yes |
| 28 | Spectrum Floating | 光谱飘动 | Hue wave | Waves of nearby hues roll across the board. | Yes | Yes |
| 30 | Digital Rain | 数字雨 | Digital rain | Green drops fall down the key columns. | No | No |
| 31 | Monochromatic Lighting Up | 单点亮 | Light on press | The board stays dark until a pressed key lights and fades. | Yes | Yes |
| 36 | Crucifix | 十字架 | Cross on press | Pressing a key sends light along its row and column. | Yes | Yes |
| 39 | Fingertip Rainbow | 指尖彩虹 | Rainbow ripple | A rainbow ripple spreads outward from each pressed key. | No | Yes |

Every effect except Off exposes a brightness slider. Missing IDs such as 10, 12, and 14 may exist in the firmware, but `hub.f.gg` never sends them and `madctl` rejects them.

> [!NOTE]
> **Why Stock HE 1.01 colors read back darker.** Stock HE 1.01 at flash addresses `0x0801C156` and `0x0801BF8E` does not store raw RGB bytes for global lighting packet `0x07 0x41`. On write, it converts RGB to integer QMK HSV, discards the color's value channel, and stores `(H, S, min(brightness, 200))`. On read-back via `0x08 0x41`, it converts `(H, S, V)` back to RGB through QMK's 256-entry `CIE1931_CURVE` at `0x08022650`. As a result, white `#ffffff` at 59% brightness, raw 117 where `CIE1931[117] = 0x27`, reads back as `#272727`, and `#d91ad9` reads back as `#270426`. Selecting Off, effect `0x00`, disables the RGB matrix before calling `rgb_matrix_sethsv`, so your color and brightness stay intact while off. Custom per-key colors under `0x07 0x42` and `0x08 0x45` store per-key `(H, S, V)` and also pass `V` through `CIE1931_CURVE` on read.

### Custom per-key colors on Stock HE 1.01

Choose effect 1, Custom, to paint individual keys.

- Colors use standard 0 to 255 red, green, and blue channels.
- The MAD60 HE V2 matrix has 5 rows by 14 columns. Row 0 is the number row and column 0 is the left edge. Nine matrix spots have no physical key: row 2 col 12, row 3 col 0, row 3 col 2, row 4 col 3, row 4 col 4, row 4 col 5, row 4 col 7, row 4 col 8, and row 4 col 13. The board stores color bytes for those slots, but nothing lights there.
- Painted colors appear at once, but `hub.f.gg` has a separate **Save** button labeled "Save customized light effect". Until you save, unplugging the keyboard may discard the changes.
- Picking a color in Custom mode also writes that color as the global primary color.
- Changing any key in `hub.f.gg` rewrites the whole board in 10 packets. The keyboard also accepts a single-key write packet, though the `hub.f.gg` UI never sends it.

### Lighting shortcut keys

In `hub.f.gg`, open **Change Key Setting** and then **Light Effect** to bind these keycodes on any key, typically on an Fn layer:

| Keycode | Label in `hub.f.gg` | Action |
| :--- | :--- | :--- |
| `0x7820` | RGB Toggle | Turn backlight on or off |
| `0x7821` | RGB Mode + | Next effect |
| `0x7822` | RGB Mode - | Previous effect |
| `0x7823` | Hue + | Step color forward around the color wheel |
| `0x7824` | Hue - | Step color backward around the color wheel |
| `0x7827` | Bright + | Increase brightness |
| `0x7828` | Bright - | Decrease brightness |
| `0x7829` | Effect + | Increase effect speed |
| `0x782A` | Effect - | Decrease effect speed |

Using these keys on the keyboard does not refresh the Lighting page in `hub.f.gg`. Reload the page to see updated values. Side Light keys in that menu apply only to the NANO 68 and do nothing on the MAD60 HE V2.

### Hardware not present on the MAD60 HE V2

- **Box light or side light.** Some MADLIONS boards such as the MAD LIGHT 60HE, MAD LIGHT 68HE, NANO68, and MAD SMART include a second case-light zone. The MAD60 HE V2 has no box light. The `hub.f.gg` app still reads the box-light block at startup, so `madctl` can read it, but `madctl` blocks writing it.
- **Sleep timer, light direction, and separate light save.** Those packet types in `hub.f.gg` belong to other keyboard families and are never sent to the MAD60 HE V2.

### Lighting lock flag

Stock HE 1.01 reports a flag named `rgbArea` inside its feature switch block. When `rgbArea` is 1, `hub.f.gg` disables the entire Lighting page. The Lighting page never changes this flag, and its original purpose is undocumented. The `madctl` tool reads `rgbArea` so you can check whether the board is blocking lighting edits.

### Model checks in `hub.f.gg`

- No firmware version gate blocks lighting controls on the MAD60 HE V2.
- The 21-effect table comes from the `hub.f.gg` model table for "MAD60 HE V2".
- The raw brightness limit of 200 comes from a second table keyed by full model name. Because "MAD60 HE V2 Ultra" is not listed, the default cap of 200 applies, whereas some other MAD 60 and 68 models allow 210.
- The box-light toggle appears only for models whose table entry lists box-light effects, which excludes "MAD60 HE V2".

### Stock HE 1.01 packet table

Every request and reply is 32 bytes, zero-padded. Colors occupy 3 bytes in R, G, B order. A write reply echoes the request.

Effect and per-key color packets use VIA command bytes `0x07` and `0x08` with a channel byte rather than the vendor `0x96` channel.

| Action | Bytes | Meaning | Sent by `hub.f.gg` on load |
| :--- | :--- | :--- | :--- |
| Read effect | `08 41` | Request current backlight settings | Yes, safe read |
| Reply | `08 41 EE xx SS RR GG BB LL` | `EE` effect, `xx` unused, `SS` speed, `RR GG BB` color, `LL` brightness | N/A |
| Write effect | `07 41 EE 00 SS RR GG BB LL` | Set effect, speed, color, and brightness. Byte 3 is always 0. | No |
| Read key colors | `08 45 RW CL 08` | Read 8 keys on row `RW` starting at column `CL`, 0 or 8 | Yes, 10 packets across rows 0 to 4, safe read |
| Reply | `08 45 RW CL NN` plus `NN` x `RR GG BB` | `NN` colors starting at byte 5. Columns 14 and 15 do not exist. | N/A |
| Write key colors | `07 42 RW CL 08` plus 8 x `RR GG BB` | Write 8 keys from column `CL`. The second row packet carries 6 real colors and 2 zero entries. | No |
| Write one key | `07 42 RW CL 01 RR GG BB` | Write 1 key. Present in the `hub.f.gg` driver but unused by the UI. | No |
| Save key colors | `03 96 12` | Save custom per-key colors. Wait 100 ms in the driver plus 500 ms in the UI. | No |
| Read box light | `02 96 21` | Read box-light block | Yes, safe read, unused on MAD60 HE V2 |
| Reply | `02 96 21 MM CF BR SP RR GG BB` | `MM` mode 0 to 4, `CF` rainbow flag, `BR` brightness 0 to 160, `SP` speed 0 to 40 | N/A |
| Write box light | `03 96 21 MM CF BR SP RR GG BB` | Never sent for MAD60 HE V2. Blocked in `madctl`. | No |
| Read feature flags | `02 96 11` | Read onboard feature block | Yes, safe read |
| Reply | `02 96 11 AR ...` | `AR` is `rgbArea`. Value 1 causes `hub.f.gg` to disable lighting controls. | N/A |

When `hub.f.gg` applies a saved profile on Stock HE 1.01, it writes the effect block, writes all key colors, and sends the save command with 50 ms pauses between steps.
