# ChipCAM for SolidCraft

**[Download the latest version (ChipCAM-windows.zip)](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-windows.zip)** · [All releases](https://github.com/chippybrown/chipcam/releases)

Windows: unzip it, close SolidCraft and run `install.cmd`. See INSTALL.txt inside the zip.


Open-source CAM companion for [SolidCraft](https://solidcraft.app) CAD. You draw the furniture in SolidCraft. ChipCAM pulls the parts apart, nests them on plywood sheets and writes the toolpaths. Then you watch the cut in 3D before the router ever moves.

Your SolidCraft design is never changed. ChipCAM reads the `.sc` file through `solidcraft-cli` and does not save to it. All CAM work goes into a companion file next to the design, `<design>.cam.json`. That file holds sheet layout, rotations, flips, excluded parts, feeds and machine settings. When you change the design and re-import, your layout and tooling stay in place, because they are keyed by part name.

> **Project status:** ChipCAM is early. It has been tested on only a few cuts so far, and features are being added as we build our own cabinets. Always check the toolpaths and the simulation before cutting.

![Nested 48x96 sheet layout](docs/screenshots/01-sheet-layout.png)
![Toolpaths, iso view](docs/screenshots/02-toolpaths-iso.png)
![Cut simulation](docs/screenshots/03-simulation.png)
![Tool library, Tools tab](docs/screenshots/04-tool-library.png)
![Tool library, Rules tab](docs/screenshots/05-tool-rules.png)

## What v1 does (2.5D sheet goods)

- **Import**: reads every solid body in a `.sc` design, including faces, edges, meshes and thicknesses. Flat panels are recognised, and each one is turned machined side up with its long axis along Y.
- **Feature recognition**: sorts dado, rabbet and groove floors by depth and inscribed width. Then:
  - each floor gets the largest tool that fits;
  - rest machining sends the corners and narrow grooves the big bit can't reach to the next smaller bit (for example a ¼" rabbet with a ⅛" back groove);
  - cut-outs are profiled with tabs.
- **Nesting**: auto-nest by thickness onto 48×96 sheets (or any size), using ChipCAM's sheet planner. You can drag parts, rotate them in 90° steps (**R**), flip them (**F**), exclude them (**X**) and move them between sheets.
- **G-code**: Masso dialect with ATC tool changes (`T# M6`), a spindle-up dwell and G28 homing. Toolpaths are pocket, profile, ramps, tabs and estimates). It writes one `.nc` per sheet, small tools first.
- **Fusion-style preview**:
  - green: cutting
  - orange: ramps
  - red: plunges and retracts
  - yellow dashed: rapids
  - markers: tabs
- **Live simulation**: a material-removal height map carved by the posted G-code, with Play/Pause/Scrub/Speed and readouts for tool, XYZ, feed, operation, depth and time. The sim reads back the exact `.nc` that gets exported, so you see what the machine will do.
- **Checks**: warnings for overlapping parts, parts off the sheet or too close to its edge, flipped parts losing their pockets, and missing tools.

## Credits

ChipCAM's toolpath engine and sheet-nesting code are adapted from earlier open-source projects; see [NOTICE](NOTICE) for the credits and licenses.

## Layout

```
crates/cam-core     library: import, part recognition, layout model (.cam.json), rest machining,
                    toolpath solve + Masso post, G-code parser for the preview/sim
crates/cam-server   the chipcam binary: tiny std-only HTTP server on 127.0.0.1:7842 with the
                    web UI embedded, plus headless "export" and "capture" subcommands
web/                Three.js UI (no build step): index.html, style.css, app.js, sim.js
examples/           dado-box-16x16.sc test design
scripts/smoke.py    headless browser check (zero console errors + screenshots)
solidcraft-bridge/  "ChipCAM" ribbon-button plugin for SolidCraft
docs/               architecture.md, cam-json.md
```

## Getting the SolidCraft plugin

The plugin adds a **ChipCAM** button to SolidCraft. Clicking it sends the open design, including changes you haven't saved, to ChipCAM. Your design's own file is not saved or changed.

1. **Install.** `install.cmd` in `ChipCAM-windows.zip` copies the plugin into `%LOCALAPPDATA%\SolidCraft\plugins\chipcam`. To do it by hand, close SolidCraft and copy the `plugin\chipcam` folder from the unzipped download into `%LOCALAPPDATA%\SolidCraft\plugins\`, so that folder holds `plugin.json`, `chipcam.wasm` and `icons`.
2. **Approve its permissions.** SolidCraft only lets a plugin use the permissions you approved when it was installed through SolidCraft. A plugin copied in by `install.cmd` or by hand has no approval yet, and a plugin that was replaced by a newer copy needs approval again. To approve it:
   1. In SolidCraft, open **Preferences > Plugins** and choose **Install plugin…**.
   2. Pick `chipcam-plugin.zip` from the unzipped download.
   3. On the confirmation screen, check the permissions and set the folder named `handoff` to `%LOCALAPPDATA%\ChipCAM\handoff` (create that folder if it isn't there), then confirm.

   The plugin asks for:
   - **Design information** (the `doc` command group): to read the open design's file path and whether it has unsaved changes.
   - **File commands** (the `file` command group): to save a copy of the design as it is right now.
   - **Read and write access to one folder**, the `handoff` folder: where that copy and the request file are written for ChipCAM.

   It does not ask for network access, and it cannot change your design's file.
3. **Restart SolidCraft fully** (close every SolidCraft window, then start it again) so it loads the plugin.
4. **Find the button.** The **ChipCAM** button is on the **Manage** tab of the ribbon. Open a design and click it. ChipCAM opens the design in your browser at http://127.0.0.1:7842.

### Plugin troubleshooting

- **The ChipCAM button is missing.** Check that `%LOCALAPPDATA%\SolidCraft\plugins\chipcam\plugin.json` exists, and that SolidCraft was fully restarted after installing. In **Preferences > Plugins**, check that ChipCAM is listed and switched on.
- **The button is there but nothing is sent, or you see a permission error.** The plugin isn't approved, or its approval is for an older copy. Approve it again with **Install plugin…** as above, with the `handoff` folder set to `%LOCALAPPDATA%\ChipCAM\handoff`.
- **ChipCAM isn't running, or http://127.0.0.1:7842 doesn't open.** ChipCAM's watcher starts at sign-in. Start it by double-clicking `ChipCAM-Watcher.vbs` in `%LOCALAPPDATA%\ChipCAM`, or run `Launch-ChipCAM.cmd` there. If something else is using port 7842, close it and start ChipCAM again.

## How to upgrade

1. Download the latest [ChipCAM-windows.zip](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-windows.zip). The file name is the same in every release, so this link always gives the newest one.
2. Close SolidCraft and unzip it.
3. Run `install.cmd`. It replaces the program and the SolidCraft plugin, and keeps the previous `chipcam.exe` as `chipcam.prev.exe`.

Your tool library (`%LOCALAPPDATA%\ChipCAM\chipcam-tools.json`) and your `.cam.json` job files are not changed by an upgrade.

## Build and run

You need Rust 1.88 or newer (`rustup update`). Everything ChipCAM builds from is in this repository, so a fresh clone builds as it is.

```sh
git clone <this repository>
cd chipcam
cargo build --release
cargo test --release
# GUI: opens http://127.0.0.1:7842 in your browser
target/release/chipcam "My Cabinet.sc"
# Headless: write one .nc per sheet next to the design (or --out DIR)
target/release/chipcam export "My Cabinet.sc" --out nc/
```

On Windows, `cargo build --release` makes `target\release\chipcam.exe`. The SolidCraft plugin is built with `solidcraft-bridge/build.sh` (needs the `wasm32-unknown-unknown` target and `wasm-tools`).

How `solidcraft-cli` is found, in order: `--cli`, then `SOLIDCRAFT_CLI`, then `PATH`, then the usual SolidCraft install folders on Windows.

## Automatic tool selection

ChipCAM picks the best tool for each cut automatically, to speed up CAM setup. For pockets, dados and rabbets it uses the biggest allowed flat end mill that fits, and clears corners the big bit can't reach with the next smaller one. The cut-out tool and the pocket tools it may choose from are set on the **Rules** tab of the Tool Library pop-out, where you can override the choice for each type of cut. The Tool Library pop-out has two tabs: **Tools** (the bits, with Import and Export) and **Rules**.

Rules are saved with the job, in the `<design>.cam.json` file next to the design, as before. The tool library file format is unchanged.

## Tool libraries

ChipCAM uses one tool library, `chipcam-tools.json`, kept in ChipCAM's own data folder: `%LOCALAPPDATA%\ChipCAM\` on Windows, or `~/.local/share/chipcam/` on Linux. Nothing in the repository is anyone's personal library.

- **Fresh install, no library**: ChipCAM starts on a small built-in starter library of common router bits in inches and mm (1/2", 1/4", 1/8" and 6 mm flat end mills, 3 mm flat, 1/4" and 6 mm ball noses, 60° and 90° V-bits). The Tool Library shows a note that this is the starter, with an **Import tool library** link. The starter is only used in memory; it is written to your own `chipcam-tools.json` the first time you save an edit or import.
- **Where the library is found**, in order: `--tools PATH`, then the `CHIPCAM_TOOLS` environment variable, then ChipCAM's own `chipcam-tools.json`, then `chipcam-tools.json` next to the design. If none is found, the starter is used.
- **Export**: the **Export** button in the Tool Library downloads `chipcam-tools.json`.
- **Import**: the **Import…** button opens a JSON file. ChipCAM checks it and shows how many tools it has, a preview list and any warnings. Then choose **Merge** (adds the new tools and replaces tools with the same number on the same machine) or **Replace** (the file becomes your library). Your current file is backed up next to it before an import is written.
- **Formats accepted**: ChipCAM's own library JSON, and Fusion 360 tool library `.json` exports (flat, ball, chamfer, radius and tapered mills; sizes converted to mm). Other files are refused with a message, and your library stays as it was.

## Roadmap

1. **ChipCAM** button in SolidCraft, through `solidcraft-bridge/`.
2. Drill and boring operations, V-carve and chamfer, and an inside-corner dogbone option.
3. Toolpaths along the part edge for labels and engraving.
4. 3D reliefs: raster and waterline from the mesh, using 3D relief ops.
5. 4th-axis rotary: wrapped and indexed toolpaths for cylinders and turned parts.
6. Laser and plasma posts for the same nesting: kerf compensation, lead-ins, pierce delays, THC.

Built for a Masso G3 5×10 router with a 16-tool ATC, but the post and the machine settings live in `.cam.json`.

## License

Dual-licensed under MIT or Apache-2.0, at your option. See NOTICE for third-party credits.
