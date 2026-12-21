# Luna sample themes

The `.theme` files can be copied to:

```
~/.config/luna/themes/          # highest priority (user)
~/.local/share/luna/themes/     # user
/usr/share/luna/themes/         # system
```

and then selected in **Settings → Appearance → Style**. The directory can also be
specified with the `LUNA_THEMES_DIR` variable (a colon-separated list of directories).

Settings offers three themes: **Default** (built-in), **Pastel** and **Aurora**.
Each theme works in **Light**, **Dark** and **Auto** mode selected with
**Settings → Appearance → Theme mode**.

## Files

| File | What it shows |
| --- | --- |
| `pastel.theme` | soft pastel palette with `[light]` and `[dark]` variants, rounded controls |
| `aurora.theme` | glassmorphism (teal glass, soft backdrop, translucent surfaces) with `[light]`/`[dark]` variants |

## Light / dark variants

A theme can provide a common geometry and separate palettes for both modes:

```ini
::Name - My theme
decorations = colorful

radius.medium = 10
metrics.button.height = 34

[light]
colors:
-window_bg: #faf6f9
-text: #39313e
-accent: #a85c86

[dark]
colors:
-window_bg: #211d26
-text: #f4ecf5
-accent: #e39bc0
```

The same keys can be written with `light.colors.text = #...` / `dark.colors.text = #...`.
Keys outside variant sections apply to both modes. Legacy files with
`appearance = light` or `appearance = dark` still work and keep forcing that palette.

## Simplest theme

```ini
::Name - My theme
appearance = dark
accent = teal

panel:
-color-bar: red
-round: false
-float: true
-transparent: 40%
```

- `color-bar` — bar color (and window headers, if `colors.headerbar_bg` is not set),
- `round` — rounded bar corners,
- `float` — floating bar (does not span the whole edge),
- `transparent` — transparency percentage, `opacity` — opacity percentage,
- colors: `#rrggbb`, `#rrggbbaa` or names (`red`, `teal`, `black`…).

## Glassmorphism

`effects.glass` (`0..1` or a percentage) enables glass surfaces — translucent cards,
soft aurora backdrop blobs, shadows and bright glass edges. It can be set globally or
per light/dark variant:

```ini
[light]
effects:
-glass: 70%

[dark]
effects:
-glass: 80%
```

Combine it with translucent `colors.card_bg` / `sidebar_bg` / `headerbar_bg`
(`#rrggbbaa`) and a bright `border`. With `effects.glass = 0` (default) all surfaces
remain opaque and classic.

Panel position (top/bottom/left/right) and tray mode (icons / icon+name)
are set in **Settings → Appearance → Panel**, not in the theme.

## Window decorations

A theme can choose the appearance of window buttons:

```ini
decorations = colorful   # luna (default, monochrome) | colorful (colored)
```

In **Settings → Appearance → Window decorations** you choose from a list with a preview:

- **Default decorations** — always monochrome Luna icons,
- **Theme decorations** — what the active theme declares (`decorations`),
- **Colored buttons** — forced colored, regardless of the theme.

The same choice applies to windows drawn by applications (CSD) and compositor frames (SSD),
so the title bar is always consistent with the content.

## Themes 2.0 (button graphics etc.)

The plan to extend the engine with assets (PNG/SVG, 9-slice, control states) is
described in [`THEMING-TODO.md`](../../../THEMING-TODO.md).
