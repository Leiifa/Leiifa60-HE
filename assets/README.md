# Assets

- `mad60-he-v2-black.png`, `mad60-he-v2-white.png`: MADLIONS's own render of the
  MAD60 HE V2 (contour keycap skins), from the official web driver
  (`https://hub.f.gg/devices/mad60/black-contour.webp` and `white-contour.webp`,
  converted to PNG, 1000 × 384). Used as the keyboard picture in the GUI.
  MADLIONS owns them: personal use with your own keyboard only, don't publish them.

Key grid in these pictures (pixels at 1000 px wide): first key's top-left at
(36, 18), one key unit = 63 px across and down. Standard 60 % widths: Tab and
`\` 1.5, Caps 1.75, Enter 2.25, Left Shift 2.25, Right Shift 2.75, bottom row
1.25 each with a 6.25 space.

`*-base.png` and `*-light.png` are made from those two by
`python tools/make_light_mask.py`: `base` is the keyboard with the red (black
version) or blue (white version) light taken out, `light` is a grey mask of
where the light was. The GUI draws `base`, then the mask filled with each key's
own colour, so the picture shows the keyboard's real lighting.

**Not the default look any more (2026-12-01).** The new window (Leiifa60 HE)
draws the keyboard in code instead, so it fits any keycaps: plain case, flat
keys, each key's real colour as glow. It uses the same grid and widths. The
render files above stay here for reference and for `examples/gpui_spike.rs`.

## Switch pictures (`switches/`)

MADLIONS's own switch pictures from the same web driver:
`https://hub.f.gg/images/axis-body/<model>/shaft1.webp`, `shaft2.webp`,
`shaft3.webp` (272 × 356, transparent). The web driver stacks them to animate
the switch: `shaft3` (inside of the top housing) at the back, `shaft2` (the
stem) on top of it and moved down by 10 px per mm at about 136 px wide, and
`shaft1` (the see-through housing) in front.

| Folder | Used for | Web driver name |
|---|---|---|
| `magneto-gaming` | type 4 (factory) and any type without its own picture | the MAD60 HE V2's own switch (`shaft: "magneto-gaming"` for USB 1122) |
| `magnetic-jade` | type 3 | Magnetic Jade |
| `magnetic-amber` | type 5 (the 4 mm switches) | Magnetic Amber |
| `magnetic-amber-pro` | type 6 | Magnetic Amber Pro |

Like the renders, they belong to MADLIONS: personal use with your own
keyboard only, don't publish them. The window says "pictures are for
reference only", as the web driver does.

`windows/leiifa60-he.manifest.xml`: the Windows manifest for `leiifa60-he.exe`
(sharp text on high-DPI screens), embedded by `build.rs`.
