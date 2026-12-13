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
  "rules": { "pocket_tools": [2, 3], "profile_tool": 2, "tabs": 4, "tab_length": 10, "spoilboard": 0.25,
             "ramp_deg": 3, "finish": 0.3, "rest_min_width": 1.5 },
  "machine": { "post": "masso", "safe_z": 6, "plunge_gap": 2, "spindle_delay_s": 4.5, "return_home": true,
               "park": false, "pause_after_tool_change": false, "dust": false, "coolant": "off", "comments": true, "compact": false },
  "feeds": { "2": { "rpm": 18000, "feed": 3800, "plunge": 1500, "pocket_step": 3, "profile_step": 5 } }
}
```

`machine.post` picks the post processor (`masso`, `linuxcnc`, `mach`, `grbl`, `fanuc`, or a custom post): a file without one means Masso. The other `machine` keys are the post options. See [post-processors.md](post-processors.md).

Parts are matched by body name. If you rename a body in SolidCraft, that part gets a fresh auto-nest placement. All lengths are in mm.
