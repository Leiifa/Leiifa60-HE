# GUI overhaul plan

Status (2026-12-01): **decided, milestones 1 to 3 done; milestones 4 (Lighting), 5 (Remap & Macros) and 6 (Advanced Keys & General Settings feature switches) built and tested read-only on the real keyboard (awaiting OK before any unverified write).** The new window is **Leiifa60 HE**
(`leiifa60-he.exe`). The old window (`madctl-gui.exe`, egui) keeps working
until the new one replaces it in milestone 7.

The goal: a window that looks and works like the reference screenshots (dark,
yellow highlight, icon rail, a big keyboard you click and drag across, setting
cards underneath, undo and redo), but only shows what the MAD60 HE V2 really
has. Nothing from the reference app's brand: no name, logo or pictures.

![Actuation Point with Z X C V B selected, white keyboard](img/leiifa-actuation.png)

## 0. Your decisions

| Question | Decision |
|---|---|
| Toolkit | **GPUI**, migrate now |
| Release builds | Install only what's needed. Done: `fxc.exe` + `d3dcompiler_47.dll` (4.9 MB, signed by Microsoft) taken from Microsoft's `Microsoft.Windows.SDK.CPP` NuGet package (10.0.28000.2957) into `%LOCALAPPDATA%\Programs\WindowsSDK-fxc\`, with the user variable `GPUI_FXC_PATH` pointing at it. No full SDK, no MSVC; the GNU Rust toolchain stays. Delete that folder to uninstall |
| Changes | Edits stay drafts. **Apply changes** writes everything pending; undo/redo; every Apply re-reads, writes, reads back and shows what the keyboard stored |
| Name | **Leiifa60 HE**, "Better driver for Madlion Mad60 HE v2": window title, About page, `leiifa60-he.exe` and its version info. The `madctl` CLI and library keep their names |
| Keyboard look | **White** by default, black selectable |
| Keycaps | **Drawn in code**, not the contour-keycap render: plain rounded case (white or black) with the cable notch and front lip of the MAD60 HE V2, flat keys with our own labels, each key's real colour as glow around its edges (lit legends on the Lighting page). Same 63 px grid and standard 60 % widths. The render files stay in `assets/` but aren't used |
| Icons | **The reference app's own icons** (your call, 2026-12-01), taken from its web bundle: Google Material Symbols (Apache 2.0) plus its own rapid-trigger drawing (personal use only). Small helper icons (check, close, arrows) are Material Symbols too. See `assets/icons/README.md` |
| Narrow windows | Like the reference: below 1440 px wide the sidebar turns into its compact, icons-only form (you can still open the full one; it then opens on top of the page). Below 1220 × 560 px the window shows "Your window is too small" instead of cutting the keyboard off. The content column stretches from 1016 to 1180 px |
| Switch pictures | MADLIONS's own switch pictures from their web driver (your idea): three layers (housing, stem, inside) so the stem moves down with the value, 10 px per mm like the web driver. Factory switch for type 4, jade for type 3, amber for type 5, amber pro for type 6 (`assets/switches/`) |

## 1. How to build and run

```
cargo run --bin leiifa60-he --features leiifa                 # test build
cargo build --release --bin leiifa60-he --features leiifa     # release (needs GPUI_FXC_PATH)
```

Options for testing: `--page quick|actuation|rapid|lighting|remap|advanced|general|switch|help`,
`--select "ZXCVB"`, `--look black`, `--layer 0|1|2|3`, `--macros`, `--adv-editor rs|socd|dks|mt|tgl`,
and `--preview-calibration`, which shows the running-calibration screen for the selected keys without sending anything. GPUI is behind the `leiifa` feature, so
`cargo build` for the CLI and the egui window doesn't build it. `build.rs`
adds the exe's version info and manifest with `windres` (GNU toolchain), only
for this binary.

Why GPUI: the spike (`examples/gpui_spike.rs`, still there) looked like the
reference with little code and ran well on this keyboard. Its picture-based
keyboard is replaced by the code-drawn one.

## 2. Screens (kept as simple as the reference)

Left icon rail: **Keyboard**, **Settings**, **Help**. Each has a short sidebar.

**Keyboard** (sidebar heading "Keyboard configuration")

| Page | What's on it | State |
|---|---|---|
| Quick Settings | Three cards: Actuation Point, Rapid Trigger, Competitive Mode | Built |
| Actuation Point | Set Actuation Point (per key, switch picture follows the value) and Visual Feedback (live depth of the selected keys, the switch moves with your first selected key, keys turn yellow as you press them). Deadzone (whole keyboard) and false-touch prevention below | Built |
| Rapid Trigger | On/off per key with "on for N keys", sensitivity, "separate press and release" | Built |
| Lighting | All 21 effects, brightness (with >= 60 % warning), speed, main colour picker, and per-key colours (live keyboard preview, drafts, undo/redo, Apply/Revert) | Built (milestone 4, tested read-only) |
| Remap | Left-of-keyboard `LAYERS ?` rail (4 real layers), Remap keys + Macros (`M1`–`M16`, `N / 3091 bytes`) tabs, 4 real 61-key presets, searchable collapsible key picker | Built (milestone 5, tested read-only) |
| Advanced Keys | `LAYERS ?` rail, all 5 real features (Rappy Snappy, SOCD, DKS, Mod Tap, Toggle Key) with editors, `Active Advanced Keys N / 20` | Built (milestone 6, tested read-only) |

**Settings** (sidebar heading "Keyboard settings")

| Page | What's on it | State |
|---|---|---|
| General Settings | Keyboard and firmware, "allow writes anyway" for unverified firmware, Reconnect, Keyboard look, **Keyboard switches** (NKRO, Win Lock, Mac Mode, WASD / Arrow Swap), the list of write-tested areas | Built (switches added in milestone 6, tested read-only) |
| Switch Selector | Switch travel on every key (tinted in the colour of its switch), pick the switch by model or by type, calibration, and a "check this key" hint from live readings | Built (milestone 3) |
| Backups | Save to a file; restore with a preview and a check afterwards | Milestone 7 |

**Help**: About (name, description, version, what's never sent) and the list
of plain-English guides in `docs/`.

Not shown, because the keyboard doesn't have them: profiles, polling-rate
setting (fixed 8 kHz), gamepad mode, case light, firmware updates.

Top bar (as in the reference): keyboard name and connection, White/Black look,
"N unsaved changes" (opens the change list) and Revert, Undo, Redo, and the
yellow **Apply changes** button.

| Change made (dots on changed keys) | Apply asks first, with the change list |
|---|---|
| ![](img/leiifa-edit.png) | ![](img/leiifa-review.png) |

| Narrow window: compact sidebar | Full sidebar opened on top | Too small |
|---|---|---|
| ![](img/leiifa-compact.png) | ![](img/leiifa-overlay.png) | ![](img/leiifa-too-small.png) |

| Rapid Trigger | Quick Settings, black keyboard |
|---|---|
| ![](img/leiifa-rapid.png) | ![](img/leiifa-quick-black.png) |

| Lighting (lit legends, real colour #270426) | Switch Selector |
|---|---|
| ![](img/leiifa-lighting.png) | ![](img/leiifa-switch.png) |

| General Settings | About |
|---|---|
| ![](img/leiifa-general.png) | ![](img/leiifa-about.png) |

### Switch Selector (Roadmap Phase 4's switch setup screen, milestone 3, built)

1. Every key shows its switch's travel (3.5, 4.0 …), tinted in the colour of
   its switch picture (jade for type 3, amber for type 5, none for the factory switch).
2. Select the keys you changed.
3. Pick the switch, like the reference's switch grid: **By model**
   ("Factory 3.5 mm" → type 4, "Geonworks Raptor HE V2" → type 3, "4 mm" →
   type 5) or **By type** (the firmware's own list, 3 to 11, with plain names).
   The tile of the type the selected keys share gets the yellow frame.
4. It's a draft like everything else: dots on the keys, the change list, undo,
   redo and Revert. If a key's actuation point or rapid trigger is past the new
   switch's travel, it's pulled down in the same step (and listed too).
5. Apply writes every switch-type change in **one config session** (per key,
   never the "set all 70" command, so empty slots and (2,12) are untouched),
   before actuation and rapid trigger, then reads back and shows what the
   keyboard stored. The change list reminds you to calibrate afterwards.
6. **Calibrate N selected keys** (or **Calibrate all keys** with nothing
   selected) asks first, then runs the same steps as `madctl calibrate`: start,
   live readings every 150 ms like the web app, keys turn amber until pressed
   past 0.5 mm, then green; **Finish and save** stores it and reads back which
   keys are calibrated. It stays off while a switch change isn't applied yet,
   and Apply stays off while calibration runs. A banner shows on every page
   while it runs.
7. **Check your switches**: press keys to the bottom; a key on a 3.5 mm-or-shorter
   type whose sensor swing is above 1330 gets a "!" ("may have a longer switch,
   check it"). It never picks the type, because the readings overlap between
   models (the whole board measured 1096-1397, the five 4 mm switches 1327-1399).

Switch types and whole-keyboard calibration are write-tested on this keyboard
(General Settings lists them), so they have no badge. **Calibrating only some
keys** shows NOT YET VERIFIED: the keyboard always calibrates every key at
once, and what it does with keys you don't press hasn't been tested. The dialog
says to give every other key one press too.

| Switch Selector, Z X C V B selected | By type, at 1280 px (compact sidebar) |
|---|---|
| ![](img/leiifa-switch.png) | ![](img/leiifa-switch-type.png) |

| K and L set to "4 mm" (a draft) | The change list |
|---|---|
| ![](img/leiifa-switch-edit.png) | ![](img/leiifa-switch-review.png) |

| "Calibrate 2 keys?" | Calibration running (`--preview-calibration`, nothing sent) |
|---|---|
| ![](img/leiifa-switch-calibrate.png) | ![](img/leiifa-switch-calibrating.png) |

First real switch-type write from the new window (by you, 2026-12-01): **Z back to
type 4 (3.5 mm)**. A read with the CLI afterwards showed Z on type 4 and X C V B
still on type 5; 61 of 61 keys report calibrated. Calibrate Z once after a
switch-type change.

### Lighting (milestone 4, built, tested read-only)

Two-card single-screen layout matching the reference (`Colours` on the left, `Effects` on the right), with only what the MAD60 HE V2 firmware supports (layered RGB, direction, width, base brightness and RT display are noted in Roadmap Phase 8 for future custom firmware):

1. **Colours** (left card): large SV gradient square, inline eyedropper + rainbow hue bar, `RGB ▾` / `HEX ▾` toggle with editable `R / G / B` or `#rrggbb` boxes (with Ctrl+V paste), and 2×6 large circular quick-colour swatches (Black/Off, the 10 presets, White). Edits the main colour on global effects, and paints selected keys live (with `NOT YET VERIFIED` badge) in `Custom` mode.
2. **Effects** (right card):
   - Top row: **Effect** dropdown (all 21 firmware effects directly) + **GLOBAL BRIGHTNESS** slider with plain `%` readout (click to type).
   - Single dark context bar: amber stability warning at ≥ 60 % brightness, `"You have selected a global effect. Its colour overrides per-key colours."` on global effects, or the `NOT YET VERIFIED` note in `Custom` mode.
   - Bottom 2-column split: spacious 2-column **EFFECT SELECTION** box grouping all 21 effects into 7 clean icon families (`Custom`, `Static`, `Breathing`, `Wave`, `Cycle`, `Reactive`, `Off`) + **EFFECT PARAMETERS** box with a `<Family> look` dropdown for the firmware variants in that group and a `Speed` slider (shown only when that effect uses speed).
3. **Live preview and drafts**: every edit stays in `madctl::draft` until **Apply changes → Write to keyboard** (shared Undo/Redo/Revert bar, yellow dots on keys whose custom colour changed, read-before-write conflict check, lighting-lock check, firmware gate, empty matrix slots and `(2,12)` preserved, read-back diff).
4. **Badges**: Backlight effect/colour writes are already verified on this keyboard (entry 04, no badge). Per-key colour writes and save (`07 42` + `03 96 12`) haven't been write-tested on hardware yet, so they carry the `NOT YET VERIFIED` badge in `Custom` mode and in the Apply review dialog.
5. **CIE 1931 / HSV read-back & white-legend fix (2026-12-01, vault journal entry 16)**: Stock HE 1.01 stores `(H, S, min(brightness, 200))` on `0x07 0x41` and runs `V` through QMK's `CIE1931_CURVE` on `0x08 0x41` read-back (so `#ffffff` at 59 % reads back as `#272727`). `madctl::features::lighting` and `madctl::draft` now predict the exact firmware read-back (`expected_readback`, `same_light`, `expected_after_write`), the `Colours` picker lifts darkened read-backs (`full_value()`), and the White keyboard look darkens high-luminance lit legends with a subtle cap tint so white/yellow/cyan legends stay crisp on `#f7f7f9` keycaps.

| Lighting page (real colour #270426, Static) | Wave edit (Wave look, Speed, 76 % warning, blue) |
|---|---|
| ![](img/leiifa-lighting.png) | ![](img/leiifa-lighting-edit.png) |

| Effect dropdown (all 21 firmware effects) | Custom per-key preview (glow + dots on changed keys) |
|---|---|
| ![](img/leiifa-lighting-dropdown.png) | ![](img/leiifa-lighting-custom.png) |

| Apply review dialog (verified vs NOT YET VERIFIED) | Black keyboard look (Cycle: Rainbow cycle) |
|---|---|
| ![](img/leiifa-lighting-review.png) | ![](img/leiifa-lighting-black.png) |

| 1280 px wide (compact sidebar) | White #ffffff at 59 % (CIE lift + white-legend contrast) |
|---|---|
| ![](img/leiifa-lighting-1280.png) | ![](img/leiifa-lighting-white.png) |

### Remap & Macros (milestone 5, built, tested read-only)

Matches the reference's `LAYERS ?` rail and two-card Remap layout while exposing only what stock HE 1.01 supports (no fake `Add Layer +`, no Profiles `P1`–`P4`, no `Fn 2`/`Fn 3`):

1. **Left-of-keyboard `LAYERS ?` rail**: vertical pill stack for all 4 real layers (`Win Base`, `Win Fn`, `Mac Base`, `Mac Fn`), yellow border on the active layer, green indicator on the keyboard's active base layer, yellow unsaved dots per layer, and a plain-English `?` help popover.
2. **Left card (`Remap keys` | `Macros` segmented switch)**:
   - **Remap keys**: plain-English instructions, selected-key readout with **Transparent** and **Reset key** quick actions, and a **SELECT A PRESET** 2×2 grid (`Default`, `Dvorak`, `Colemak`, `Workman` — all 4 produce real 61-key draft changes while preserving empty matrix slots).
   - **Macros (`M1`–`M16`)**: 4×4 slot picker with live memory bar (`N / 3091 bytes`), **Bind M1–M16 to key**, **Clear**, insert-mode pills (`Tap`, `Down`, `Up`), `+ Delay`, click-to-edit millisecond waits, step reorder (`↑`/`↓`), and delete.
3. **Right card (searchable collapsible key picker)**: real text input (`Search for a character` with typing, backspace, clear button, Esc, and live filtering) above 6 collapsible accordion sections: **Basic Characters**, **Extended Characters**, **Functions** (only real MAD60 HE V2 keycodes), **Media and Audio control**, **Mouse**, and **Macros (`M1`–`M16`)**.
4. **Safety & drafts**: every edit goes through `madctl::draft` (undo/redo/Revert, yellow per-layer dots, blocked bootloader/wipe keycodes `0x7C00`/`0x7C03`, empty matrix slots & `(2,12)` preserved, read-before-write conflict check, firmware gate, and read-back diff). Keymap and Macros carry `NOT YET VERIFIED` badges until write-tested on real hardware.

| Remap (Win Base, A selected, white keyboard) | Remap (Win Fn layer, black keyboard) |
|---|---|
| ![](img/leiifa-remap.png) | ![](img/leiifa-remap-fn.png) |

| Macros tab (`M1`–`M16`, `16 / 3091 bytes`) |
|---|
| ![](img/leiifa-remap-macros.png) |

### Advanced Keys & General Settings feature switches (milestone 6, built, tested read-only)

1. **Advanced Keys page**: shares the `LAYERS ?` rail beside the keyboard and shows a two-card layout:
   - **Left card (`Add Advanced Key`)**: spacious vertical tile list for all 5 real MAD60 HE V2 features — **Rappy Snappy**, **Snappy Tappy (SOCD)**, **Dynamic Keystroke (DKS)**, **Mod Tap**, and **Toggle Key** (OKS is never offered). Clicking any tile opens an in-card editor that accepts keyboard clicks for key assignment, inline searchable keycode picking, DKS 4-point timeline toggling (`1.0 / 3.0 mm`), Mod Tap hold time (`10–1000 ms`), and RS/SOCD trigger travel (`0.10–3.50 mm`) + Quick trigger toggle.
   - **Right card (`Active Advanced Keys N / 20`)**: enforces the real 20-slot hardware limit across all 5 types, with click-to-edit and delete.
   - **Write order**: `madctl::draft` always writes DKS and Tap-Dance slots before writing Keymap bindings pointing to them.
2. **General Settings feature switches**: added the **Keyboard switches** card with **NKRO (All-key rollover)**, **Win Lock**, **Mac Mode**, and **WASD / Arrow Swap** toggles, each with its own `?` help popover, integrated into `madctl::draft` (preserving `rgb_area` untouched on merge). All Advanced Keys and Keyboard switches keep `NOT YET VERIFIED` badges until hardware write-tested.

| Advanced Keys (5 real types + `0 / 20` active list) | SOCD editor (`A + D`, 4 priority modes, travel + RT) |
|---|---|
| ![](img/leiifa-advanced.png) | ![](img/leiifa-advanced-socd.png) |

| DKS editor (`W`, 4 bindings × 4 travel points) | General Settings (**Keyboard switches** card) |
|---|---|
| ![](img/leiifa-advanced-dks.png) | ![](img/leiifa-general-switches.png) |

### "?" popovers and motion

| Hover a "?" (Actuation Point) | Pinned, NOT YET VERIFIED note (Competitive mode) |
|---|---|
| ![](img/leiifa-help-hover.png) | ![](img/leiifa-help-unverified.png) |

| 1280 px: flips to the left at the right edge | 1280 × 800: flips above near the bottom |
|---|---|
| ![](img/leiifa-help-flip-left.png) | ![](img/leiifa-help-flip-above.png) |

Mid-animation frames (taken about 60-70 ms in):

| Menu highlight sliding, page fading in | Sidebar going compact |
|---|---|
| ![](img/leiifa-motion-nav.png) | ![](img/leiifa-motion-sidebar.png) |

| Narrow-window sidebar sliding out from behind the rail | Toast fading in | Dialog fading in |
|---|---|---|
| ![](img/leiifa-motion-overlay.png) | ![](img/leiifa-motion-toast.png) | ![](img/leiifa-motion-dialog.png) |

## 3. Building blocks

| Piece | Notes |
|---|---|
| Keyboard view | Drawn in code (`src/bin/leiifa60-he/keyboard.rs`): case, cable notch, lip, plate, keys at 63 px per unit with the library's (now standard) widths. Glow in each key's real colour on every page; lit legends on Lighting. Small value in the corner per page, a yellow dot on keys with unsaved changes. Click toggles, drag paints (or erases if you start on a selected key), Ctrl+A all, Esc clears |
| Slider + number box | Vertical (actuation) and horizontal. Drag, − / + buttons, or click the number and type (Enter to set, Esc to cancel). Snaps to the step (0.02 mm, 0.01 mm with Competitive mode; 0.02 mm deadzone). Top end = the shortest switch travel among the selected keys. "mixed" when they differ. One drag = one undo step |
| Toggle | Pill with ✓ / ✕, and a "−" when the selected keys differ |
| Card | Title, "?" help, body, "NOT YET VERIFIED" badge |
| "?" help popover | Every "?" (card titles, page titles, "Separate press and release"). Hover shows a short plain-English explanation: what the setting does and how to pick a value, plus the NOT YET VERIFIED note where it applies. Click pins it open; a click outside or Esc closes it. Dark panel, rounded, soft shadow, 320 px wide. It sits below and to the right of its "?", flips to the left near the right edge and above near the bottom, and never leaves the window. Texts live in `src/bin/leiifa60-he/help.rs` |
| Motion | Quick ease-out, 150-220 ms (`fx.rs`): the sidebar's width slides between compact and full (labels fade in as it opens); the active menu item's highlight slides to the new item; hover backgrounds on menu items, buttons, tiles and segmented switches fade instead of snapping; the title and cards below the keyboard fade and slide up on a page change; the narrow-window sidebar slides out from behind the rail while its dim backdrop fades in; toasts and dialogs fade and rise a few pixels into place. GPUI 0.2.2 can't scale a box, so "scale in" became "rise in". The keyboard, sliders and drag-selection have no animation and stay instant |
| Switch picture | MADLIONS's three layers; the stem moves 10 px per mm |
| Rail + sidebar | As in the screenshots. The collapse button switches the sidebar to its compact, icons-only form (as in the reference), and it goes compact by itself in narrow windows |
| Toasts | Bottom-right. Success fades after 5 s; errors stay until closed and say what the keyboard stored |
| Banners | Keyboard not connected (unsaved changes kept); unverified firmware |

The library's layout table now has the standard widths (Tab and `\` 1.5, Caps
1.75, Enter 2.25, Left Shift 2.25, Right Shift 2.75, bottom row 1.25, space
6.25; every row is 15 units), so the old window and the CLI match too.

## 4. Changes, undo and Apply (`madctl::draft`, done)

- **Stored** = what the keyboard said last. **Draft** = stored + your edits.
  **Changes** = the difference, per area (switch type, actuation, rapid
  trigger, deadzone, competitive mode, false-touch prevention, backlight
  effect/colour, per-key colours).
- Edits only change the draft. Nothing is sent until **Apply changes**, which
  first shows the change list ("Apply these changes?").
- **Undo / Redo** (Ctrl+Z / Ctrl+Y) step through edits; selecting keys isn't an
  undo step. **Revert** drops all drafts (and can be undone).
- **Apply** runs one job on the keyboard thread:
  1. refuses anything aimed at an empty matrix slot;
  2. reads everything again (read before write) and the switch types;
  3. skips an area if the keyboard no longer matches "stored" (your edits stay,
     you see what changed and can Apply again);
  4. firmware gate per area (verified firmware, or "allow writes anyway");
  5. checks every value against that key's own switch travel and the
     Competitive-mode limits it will have;
  6. merges your edits into what was just read (read-modify-write, so empty
     slots and slot (2,12) are written back as they were). Up to 4 changed keys
     are written one by one, more use the 70-key write; both are write-tested;
  7. Competitive mode goes on first, switch types next (they decide how far
     actuation and rapid trigger may go), Competitive mode off last;
  8. reads back, compares, and reports per area: saved, stored something else
     (with each difference), not written (why).
- Competitive mode, false-touch prevention and per-key colours keep the "NOT YET VERIFIED" badge
  and the dialog warns about them until they pass a write test (Roadmap Phase 3).
- Still never sent: 0A, 0B, 06, 03 96 15, anything with byte 1 = 0x98. No
  firmware flashing. These blocks live in the library.
- 34 unit tests in `src/draft.rs` (54 library tests total): undo/redo, drag
  grouping, revert, change list, plan, merge keeps empty slots and (2,12),
  refusing empty slots, per-switch limits, 0.01 mm needs Competitive mode,
  rebase after a re-read, partial Apply; switch types (draft, clamping,
  per-key plan, write order, rebase, read-back); lighting (effect/brightness/speed/colour,
  per-key colours, CIE 1931 read-back); keymap & presets (Default/Dvorak/Colemak/Workman,
  blocked keycodes `0x7C00`/`0x7C03`, empty-slot safety); macros (3091-byte limit,
  0xFF delay read-back); advanced keys (DKS/MT/TGL/RS/SOCD, DKS/TD-before-Keymap
  write order, OKS refusal, 20-key limit); and feature switches (`rgb_area` preserved,
  all unverified areas marked).
- `madctl::switch_check` (3 tests): the swing meter for the hint and the
  calibration progress counter. `madctl::switches` gained the switch models,
  plain names and the hint threshold (2 tests).

## 5. The keyboard thread (`madctl::worker`, done)

- Moved into the library, no UI code. It takes a "wake the window" callback:
  egui asks for a repaint, GPUI sends on a channel the window awaits. Nothing
  polls on a timer.
- Connects by itself when the keyboard is plugged in, checks every 2 s that it's
  still there, and tells the window about unplugging. Each new connection reads
  everything again; unsaved edits are kept.
- Live depth: read between jobs (jobs go first), only the newest reading is
  kept, only while Actuation Point or Switch Selector is open (about 70
  readings a second), or while calibrating (every 150 ms, like the web app).
- The firmware gate stays inside each job (`caps.require(..)`).
- Both windows use it; the egui window works as before.

## 6. Milestones (each one usable on its own)

| # | What you get | Writes | State |
|---|---|---|---|
| 0 | Plan and spike | None | Done |
| 1 | New window: rail, sidebars, top bar, toasts, connection and firmware gate, keyboard with selection, values shown read-only. Shared keyboard thread in the library; layout widths corrected | None | **Done** |
| 2 | Quick Settings, Actuation Point (+ deadzone, live depth), Rapid Trigger, with undo/redo and Apply/Revert | Proven-safe areas only | **Done** (first Apply verified on K actuation, K rapid trigger and deadzone with full backup diff, 2026-12-01) |
| 3 | Switch Selector and calibration, "?" popovers, menu motion | Proven-safe areas only (calibrating only some keys: NOT YET VERIFIED) | **Done** (switch-type Apply verified on Z, whole-keyboard calibration verified from the new window, 61/61 calibrated, 2026-12-01; partial-key calibration remains NOT YET VERIFIED) |
| 4 | Lighting (21 effects, brightness/speed/colour, per-key colours with live preview, drafts and Apply) | Backlight effect verified; per-key colours: NOT YET VERIFIED | **Built** (tested read-only on the real keyboard, 2026-12-01; awaiting OK for first Apply) |
| 5 | Remap (4 layers, presets, searchable collapsible picker) & Macros (`M1`–`M16`, `N / 3091 bytes`) | NOT YET VERIFIED until write-tested | **Built** (tested read-only on the real keyboard, 2026-12-01; awaiting OK for first Apply) |
| 6 | Advanced Keys (RS, SOCD, DKS, Mod Tap, Toggle Key, `N / 20`) & General Settings switches (NKRO, Win Lock, Mac Mode, WASD Swap) | NOT YET VERIFIED until write-tested | **Built** (tested read-only on the real keyboard, 2026-12-01; awaiting OK for first Apply) |
| 7 | Backups, Help guides, app icon, one .exe in `D:\Madlions\`. Then retire the egui window (only with your OK) | — | |

## 7. Risks

- **GPUI is young**: its API changes; the version is pinned (`=0.2.2`).
- **Missing widgets**: text box, slider and dropdown are ours. The number box
  takes digits only; a real text box is needed for Remap's search (milestone 5).
- **Rewrite could drop a safety check**: all writes go through the library
  functions the CLI uses; the window never builds raw packets; unit tests on the
  change model; read-back on every Apply.
- **Two windows for a while**: the egui window stays until milestone 7.
- **The switch pictures belong to MADLIONS**: fine for your own use; don't publish them.
- The GNU linker warns "multiple non-default manifests" (MinGW adds its own
  default one). Harmless: the exe carries ours.
