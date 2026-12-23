# Architecture

```
 SolidCraft .sc ──solidcraft-cli (read-only: model.faces / model.edges / inspect.measure / OBJ)──▶ ImportedDesign
        │                                                                                        │
        │                                                     parts::build  (flat-panel test, face-up,
        │                                                     canonical frame, floor regions + widths)
        ▼                                                                                        ▼
 <design>.cam.json  ◀──── project::merge (placements keyed by part name survive re-import) ── PartGeom[]
        │
        ▼
 toolpaths::solve ── per sheet: place parts ─▶ group floors by depth/tool ─▶ rest::rest_regions
        │             (ops::pocket / ops::profile with ramps + tabs, setup::Post Masso,
        │              estimate) ─▶ G-code text ─▶ gcode::parse ─▶ typed moves
        ▼
 cam-server  /api/state · /api/import · /api/layout · /api/autonest · /api/settings · /api/export · /api/gcode
        ▼
 web/app.js (three.js scene, layout editing, colour-coded paths)  +  web/sim.js (height-map stock sim)
```

## Canonical part frame
Each part is set with its machined side up and its long axis along Y. Its lower-left corner sits at (0,0) and Z runs from 0 to the thickness. A placement is `{sheet, x, y, rot, flip, excluded}`, where `rot` counts quarter-turns CCW. A flip mirrors X first and turns the part over. Its floors are then on the underside, so they get dropped and you see a warning.

## Tool choice and rest machining
Each floor (a dado, rabbet or groove bottom) gets the largest pocket tool whose diameter fits its inscribed circle. Anything that tool can't reach is worked out as `region − offset(offset(region, −r), +r)` with cavalier_contours. That leftover goes to the next smaller tool. Slivers narrower than `max(rules.rest_min_width, ½ × small tool)` are only corner cusps and get skipped.

## Preview data
The server parses its own G-code back into moves. Each move is 12 floats: `[kind, x0, y0, z0, x1, y1, z1, tool, feed, op, line, seconds]`. Kind 0 is rapid, 1 cut, 2 ramp, 3 plunge, 4 retract. Arcs are sampled. The browser draws these moves and also simulates them, so the preview and the sim always match the file you run.

## 3D relief
A relief job is independent of sheet nesting. `mesh` reads STL or 3MF; a grayscale PNG/JPEG becomes a heightmap (white high). The model is scaled to the requested X/Y size and Z depth and placed on the stock (Z0 = stock top). Finishing uses a drop-cutter on the mesh so a ball-nose or tapered ball-nose never gouges. Roughing is Z-level or raster, with a leave-stock allowance. Paths clip to a rectangle or the relief outline; an optional profile cuts the panel out. The Masso program ends by retracting and homing Z while the spindle still runs, then `M5`, `G30`, `M30`.

## Growing past 2.5D
- `Floor` and `Placement` are generic, so new operation kinds can be added to `toolpaths`, each producing G-code plus typed moves.
- The sim works on any move list. Rotary would add an A column and a cylindrical height map.
- Laser and plasma would reuse the nesting and swap the post: kerf offset in place of tool radius, with pierce and lead-in moves.
