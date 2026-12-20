# Luna sample themes

The `.theme` files can be copied to:

```
~/.config/luna/themes/          # highest priority (user)
~/.local/share/luna/themes/     # user
/usr/share/luna/themes/         # system
```

and then selected in **Settings → Appearance → Style**. The directory can also be
specified with the `LUNA_THEMES_DIR` variable (a colon-separated list of directories).

## Files

| File | What it shows |
| --- | --- |
| `nord.theme` | classic `key = value` syntax, dark palette |
| `paper.theme` | light palette + geometry changes (radii, control height) |
| `redluna.theme` | readable `::Name` syntax, `panel:` section |
| `full-example.theme` | **all** supported keys (palette, syntax, spacing, radii, typography, metrics, panel) |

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
