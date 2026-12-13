# <design>.cam.json

This is the companion file next to the `.sc`. ChipCAM is the only thing that writes it. The CAD file is never touched.

```json
{
  "format": "solidcraft-cam-studio", "version": 1,
  "design": "dado-box-16x16.sc",
  "sheet": { "width": 1219.2, "length": 2438.4, "margin": 12.7, "spacing": 12.7 },
  "sheets": [ { "thickness": 12.0 }, { "thickness": 6.0 } ],
  "parts": {
    "Left Side": { "sheet": 0, "x": 12.7, "y": 12.7, "rot": 0, "flip": false, "excluded": false }
  },
  "rules": { "material": "Plywood", "tool_pick": "auto", "pocket_tools": [2, 3], "profile_tool": 2, "tabs": 4, "tab_length": 10, "spoilboard": 0.25,
             "ramp_deg": 3, "finish": 0.3, "rest_min_width": 1.5 },
  "machine": { "post": "masso", "safe_z": 6, "plunge_gap": 2, "spindle_delay_s": 4.5, "return_home": true,
               "park": false, "pause_after_tool_change": false, "dust": false, "coolant": "off", "comments": true, "compact": false },
  "tool_overrides": { "S1 cut-outs": 1 },
  "feeds": { "2": { "rpm": 18000, "feed": 3800, "plunge": 1500, "pocket_step": 3, "profile_step": 5 } }
}
```

`machine.post` picks the post processor (`masso`, `linuxcnc`, `mach`, `grbl`, `fanuc`, or a custom post): a file without one means Masso. The other `machine` keys are the post options. See [post-processors.md](post-processors.md).

`rules.material` is one of `Plywood` (the default), `MDF`, `Melamine / particleboard`, `Hardwood`, `Softwood` or `Plastic / acrylic` (another name, such as a custom library material, is kept and treated like plywood). `rules.tool_pick` is `auto` (the default: ChipCAM picks the bits from the library) or `manual` (`pocket_tools` and `profile_tool` are used, as in earlier versions). `tool_overrides` is optional: it maps a cut to a tool number and is written only when you chose a bit for a cut with the **Tool** menu on the Operations tab. The key is the sheet, the cut and, for pockets, the depth and the bit the automatic pick gave it: `S1 cut-outs`, `S1 pocket 6 T1`. A key that matches no cut is ignored with a warning. Files without these keys open as plywood, automatic, no overrides. See [the README](../README.md#automatic-tool-selection).

Parts are matched by body name. If you rename a body in SolidCraft, that part gets a fresh auto-nest placement. All lengths are in mm.
