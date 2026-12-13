# Post processors

A post processor decides how the toolpaths are written as G-code for your controller. Pick one next to **Export** in the top bar (or with `--post` on the command line). It is saved in the job's `.cam.json` as `machine.post`; a job with no post uses Masso, as before.

| Post | id | Files | Tool change | Notes |
|---|---|---|---|---|
| Masso (default) | `masso` | `.nc` | `T# M6` with the next tool preloaded | 16-tool ATC, `G28` homing, `M30`. **The only post run on a real machine.** |
| LinuxCNC | `linuxcnc` | `.ngc` | `T# M6`, then `G43 H#` | `M2` at the end |
| Mach3 / Mach4 | `mach` | `.tap` | `T# M6`, then `G43 H#` | Also reads fine on UCCNC |
| GRBL | `grbl` | `.nc` | none: the program stops (`M0`) with a comment | For GRBL, grblHAL and FluidNC: re-zero Z after each hand change |
| Generic Fanuc-style | `fanuc` | `.nc` | `T# M6`, then `G43 H#` | `%`, an `O1000` program number, numbered lines, `G91 G28` parking, `M30` |

**Only Masso has been tested on a real machine.** The others follow each controller's documented conventions, but check the G-code in a simulator (or with an air cut) before you cut. Every non-Masso program says so in a comment at the top, and ChipCAM shows a warning. Tell us what you find: a post that needs a tweak is a small, easy pull request.

## Options

Under **Post options** in the top bar: plain-English switches saved per job in `.cam.json` (`machine`). Each post writes them in its own dialect, and skips or comments out whatever its controller can't do (a warning says so).

| Option | `machine` key | Default |
|---|---|---|
| Park the tool when done (X, Y mm, at safe Z) | `park`, `park_x`, `park_y` | off |
| Return to home (machine zero) at the end | `return_home` | on |
| Spindle warm-up at the start: wait N seconds (`G4`) | `spindle_delay_s` (0 = none) | 4.5 s |
| Pause after each tool change (`M0`), to check the tool | `pause_after_tool_change` | off |
| Dust collector / vacuum on before cutting, off after (your M-code or output) | `dust`, `dust_on`, `dust_off` | off; codes default to `M64 P1` / `M65 P1` |
| Coolant / mist (`M8` / `M7`, then `M9`) | `coolant`: `off`, `mist`, `flood` | off |
| Safe Z height (mm) | `safe_z` | 6 |
| Add line numbers (`N10`, `N20` ...) | `line_numbers` (missing: as the post does) | as the post does |
| Include comments | `comments` | on |
| Compact output (see below) | `compact` | off |

The dust collector codes depend on how your machine is wired: `M64 P1` / `M65 P1` switch digital output 1 on LinuxCNC and similar controllers. Use the M-code or output your controller documents. GRBL has no such codes, so there the dust collector lines are comments only. Fanuc dust and coolant M-codes are set by the machine builder: check yours.

Spindle warm-up is a wait only; a stepped speed ramp is not written. A hand-change post (GRBL) already stops at every tool change, so "Pause after each tool change" adds nothing there.

## Readable G-code (default) and compact output

By default the G-code is written for people to read: a header, a heading before each tool change, a comment for each part and operation, and a footer. Everything is a comment in the post's own comment style (parentheses, or semicolons in a custom post), cut to 72 characters, with only letters, digits and `. , : - _ / + =`. The code itself is the same as in compact output.

```
( JOB: dado-box-16x16 Sheet 2 6mm )
( Sheet 2 of 2 )
( Generated 2026-12-13 by ChipCAM 0.5.1 )
( Post: Masso )
( Units: millimetres )
( Sheet size: 1219.2 mm x 2438.4 mm x 6 mm )
( Material: Plywood )
( Parts on this sheet: 1 )
( Estimated cut time: 1 min 03 s )
( Tools: )
( - T2: 6.35 mm 1/4in Flat Endmill )

( TOOL CHANGE: T2 1/4in Flat Endmill )
T2 M6
...
( -- S2 Cut-outs -- )
( OPERATION: Profile cut-out with T2 1/4in Flat Endmill )
( Depth 6.25 mm, 2 passes, 4 tabs per part )
( Parts: 1 )

( Part 1 of 1: Back )
G0 Z6.000
...
( END OF dado-box-16x16 Sheet 2 6mm )
( 1 parts, estimated 1 min 03 s )
( Post: Masso )
M30
```

Switch on **Compact output** for very large files: only the plain operation comments, as ChipCAM wrote before readable output existed. **Include comments** off removes every comment and blank line.

## Custom posts

For a controller that isn't listed, make a small JSON file named `<name>.post.json`, in the folder with the design or in ChipCAM's `posts` folder (`%LOCALAPPDATA%\ChipCAM\posts` on Windows, `~/Library/Application Support/ChipCAM/posts` on macOS, `~/.local/share/ChipCAM/posts` on Linux). It appears in the picker. It starts from a built-in post (`base`) and changes only what you name; every key is optional, and a misspelled key is an error, not ignored.

```json
{
  "name": "Shop Mach3",
  "base": "mach",
  "extension": "tap",
  "decimals": 3,
  "arcs": "ij",
  "line_numbers": false,
  "safety_line": "G54 G40 G49 G80 G94",
  "dust_on": "M64 P2",
  "dust_off": "M65 P2"
}
```

| Key | Values | What it does |
|---|---|---|
| `name` | text | Shown in the picker and in file names |
| `base` | `masso`, `linuxcnc`, `mach`, `grbl`, `fanuc`, `marlin` (default `grbl`) | The post to start from |
| `extension` | `nc`, `ngc`, `tap`, `gcode`, ... | File ending, no dot |
| `comment` | `paren`, `semicolon` | `( text )` or `; text` |
| `pause` | `msg_m0`, `m117_m0` | `(MSG, text)` then `M0`, or `M117 text` then `M0` |
| `dwell` | `p_seconds`, `p_millis`, `s_seconds` | `G4 P2.5`, `G4 P2500` or `G4 S2.5` |
| `line_numbers`, `percent` | true/false | `N10` numbering; a `%` line first and last |
| `program_number` | 1 to 9999 | `O1000` after the first `%` |
| `end` | `M30`, `M2`, `none` | Last line |
| `tool_change` | `m6`, `pause` | `T# M6`, or stop for a hand change |
| `tool_offset` | true/false | `G43 H#` after a tool change |
| `one_code_per_line` | true/false | `G21` and `G90` on lines of their own |
| `decimals` | 1 to 6 | Decimal places of coordinates |
| `arcs` | `ij`, `r`, `lines` | `G2/G3` with centre offsets, with a radius (a whole circle keeps `I J`), or short `G1` lines |
| `units` | `mm`, `inch` | Units of the program |
| `spindle_speed_first` | true/false | `S18000 M3` rather than `M3 S18000` |
| `park_g28` | true/false | End with `G91 G28 Z0.` and `G91 G28 X0. Y0.` |
| `safety_line` | codes | A line of modal codes after the units (letters, digits, spaces, `.`, `-`) |
| `dust_on`, `dust_off`, `dust_supported` | codes, true/false | Default dust collector codes; `false` turns them into comments |

Select it per job with the picker, or `machine.post` in `.cam.json` (its name, or a path), or `chipcam export design.sc --post shop-mach3`. A custom post is never marked as tested.

An example is in `examples/posts/shop-mach3.post.json`.

## Command line

```
chipcam export design.sc --post linuxcnc          # masso (default), linuxcnc, mach, grbl, fanuc, or a custom post
chipcam export design.sc --post shop-mach3 --compact
```

`--post` and `--compact` are saved in the job's `.cam.json` like the picker.
