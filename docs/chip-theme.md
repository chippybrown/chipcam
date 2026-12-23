# Chip family theme

ChipCAM and ChipCAD share one look: the milled-chip logo, blue brand wordmark, 46 px toolbar, left icon dock, left parts panel, 7 px rounded controls, number-field focus ring, and Light / Dark / Slate Blue / System themes.

## Shared file

`web/chip-theme.css` holds the tokens and chrome both apps can load.

| Token | Light | Dark | Slate Blue |
| --- | --- | --- | --- |
| `--bg` | `#f1f5f9` | `#181a1f` | `#162032` |
| `--panel` | `#ffffff` | `#22252d` | `#1d2a40` |
| `--panel-alt` | `#f8fafc` | `#1e2128` | `#1a2639` |
| `--border` | `#dbe2ea` | `#363b47` | `#31435f` |
| `--text` | `#0f172a` | `#e6e9ef` | `#e5eefb` |
| `--muted` | `#64748b` | `#a3abbb` | `#a3b6d1` |
| `--accent` | `#2563eb` | `#60a5fa` | `#60a5fa` |
| `--radius` | `7px` | same | same |

Theme is stored as `chipcam.theme` (`light`, `dark`, `slate-blue`, `system`). ChipCAD uses the same values under `chipcad.theme`. The two apps run on different ports, so each keeps its own saved choice until a later shared-window merge.

## Icons

`web/icons.js` uses ChipCAD’s 24×24 stroke language (1.8 px, round caps, soft fills) and the same semantic colours: slate for import/export, amber for nest and tools, violet for arrange/rotate/flip, cyan for views, coral for cut operations.

ChipCAD can load this file, or ChipCAM can load ChipCAD’s `icons.js`, once the products share a window. Until then each app ships the matching set.

## What stays ChipCAM-only

`web/style.css` is layout for sheets, toolpaths, the simulation bar and the Tool Library. The simulation bar still uses fixed readout widths and `overflow: hidden` so changing X/Y/Z text cannot resize the viewport.
