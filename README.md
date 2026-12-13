# ChipCAM for SolidCraft

**Download the latest version:** [Windows](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-windows.zip) · [macOS](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-macos.zip) · [Linux](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-linux-x86_64.tar.gz) · [All releases](https://github.com/chippybrown/chipcam/releases)

Runs on Windows, macOS and Linux. Downloads and install steps for each are under [Platforms](#platforms).


Open-source CAM companion for [SolidCraft](https://solidcraft.app) CAD. You draw the furniture in SolidCraft. ChipCAM pulls the parts apart, nests them on plywood sheets and writes the toolpaths. Then you watch the cut in 3D before the router ever moves.

Your SolidCraft design is never changed. ChipCAM reads the `.sc` file through `solidcraft-cli` and does not save to it. All CAM work goes into a companion file next to the design, `<design>.cam.json`. That file holds sheet layout, rotations, flips, excluded parts, feeds and machine settings. When you change the design and re-import, your layout and tooling stay in place, because they are keyed by part name.

> **Project status:** ChipCAM is early. It has been tested on only a few cuts so far, and features are being added as we build our own cabinets. Always check the toolpaths and the simulation before cutting.

![Nested 48x96 sheet layout](docs/screenshots/01-sheet-layout.png)
![Toolpaths, iso view](docs/screenshots/02-toolpaths-iso.png)
![Cut simulation](docs/screenshots/03-simulation.png)
![Tool library, Tools tab](docs/screenshots/04-tool-library.png)
![Tool library, Rules tab](docs/screenshots/05-tool-rules.png)

## Platforms

ChipCAM runs on Windows, macOS and Linux, wherever SolidCraft runs. SolidCraft is released for all three ([its downloads](https://github.com/tangency-labs/solidcraft/blob/main/docs/downloads.md)), and so is `solidcraft-cli`, which ChipCAM uses to read your designs. The SolidCraft plugin is WebAssembly, so the same plugin works everywhere.

| System | Download (always the newest release) | Install |
| --- | --- | --- |
| Windows (x86-64) | [ChipCAM-windows.zip](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-windows.zip) | Close SolidCraft, unzip, run `install.cmd` |
| macOS (Apple silicon and Intel, one universal build) | [ChipCAM-macos.zip](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-macos.zip) | Unzip, clear the quarantine flag (below), run `./install.sh` |
| Linux (x86-64, built on Ubuntu 22.04, so glibc 2.35 or newer) | [ChipCAM-linux-x86_64.tar.gz](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-linux-x86_64.tar.gz) | `tar xzf ChipCAM-linux-x86_64.tar.gz`, then `./install.sh` in the new folder |

The SolidCraft plugin is also available on its own: [chipcam-plugin.zip](https://github.com/chippybrown/chipcam/releases/latest/download/chipcam-plugin.zip). Every download has the same name in every release, so these links always give the newest one. Checksums are in `SHA256SUMS.txt` on the [release page](https://github.com/chippybrown/chipcam/releases/latest).

**macOS: the build is not signed, and it has not been tested on real Mac hardware yet.** GitHub builds it, and checks that it starts, but nobody has run it on a Mac. macOS blocks unsigned downloads the first time. Clear the block once, in the unzipped folder:

```sh
xattr -dr com.apple.quarantine .
./install.sh
```

Or right-click `chipcam` in Finder, choose **Open**, then **Open** again; or allow it under **System Settings > Privacy & Security > Open Anyway**. If something doesn't work, please [open an issue](https://github.com/chippybrown/chipcam/issues).

`install.sh` (Linux and macOS) installs into your home folder and needs no sudo. It copies `chipcam` into ChipCAM's data folder, links it as `chipcam` in `~/.local/bin`, and copies the SolidCraft plugin into SolidCraft's plugins folder. It never replaces your tool library. Options: `--no-plugin`, `--no-launcher`, `--autostart` (start the SolidCraft watcher at login), `--plugins-dir DIR`. Run `chipcam paths` at any time to see where ChipCAM keeps its files and which `solidcraft-cli` it found.

Where things are:

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| ChipCAM data folder (your tool library, `handoff/`) | `%LOCALAPPDATA%\ChipCAM` | `~/Library/Application Support/ChipCAM` | `$XDG_DATA_HOME/ChipCAM`, or `~/.local/share/ChipCAM` |
| SolidCraft plugins folder | `%LOCALAPPDATA%\SolidCraft\plugins` | `~/Library/Application Support/SolidCraft/plugins` | `$XDG_DATA_HOME/solidcraft/plugins`, or `~/.local/share/solidcraft/plugins` |
| `solidcraft-cli` (searched after `PATH`) | `C:\Program Files\SolidCraft`, `%LOCALAPPDATA%\Programs\SolidCraft` | `/Applications/SolidCraft.app/Contents/MacOS/` (also `~/Applications`), `/usr/local/bin`, `/opt/homebrew/bin` | `/usr/bin` (.deb and .rpm), `/usr/local/bin`, `~/.local/bin`, `/opt/solidcraft/bin` |

The SolidCraft folders are from [SolidCraft's documentation](https://docs.solidcraft.io/guide/troubleshooting.html). If your `solidcraft-cli` is somewhere else (an AppImage, Flatpak or Snap install, for example, doesn't put one on your `PATH`), set the `SOLIDCRAFT_CLI` environment variable to its full path, or start ChipCAM with `--cli PATH`. The plugin's `handoff` folder is the `handoff` folder inside ChipCAM's data folder, whichever system you are on; the next section shows how to set it.

Other systems (Linux on ARM, Windows on ARM) have no download yet; [build from source](#build-and-run). It's plain Rust with no system libraries.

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

1. **Install.** `install.cmd` in `ChipCAM-windows.zip` copies the plugin into `%LOCALAPPDATA%\SolidCraft\plugins\chipcam`. On macOS and Linux, `install.sh` does the same into SolidCraft's plugins folder (see [Platforms](#platforms)). To do it by hand, close SolidCraft and copy the `plugin\chipcam` folder from the unzipped download into `%LOCALAPPDATA%\SolidCraft\plugins\`, so that folder holds `plugin.json`, `chipcam.wasm` and `icons`.
2. **Approve its permissions.** SolidCraft only lets a plugin use the permissions you approved when it was installed through SolidCraft. A plugin copied in by `install.cmd` or by hand has no approval yet, and a plugin that was replaced by a newer copy needs approval again. To approve it:
   1. In SolidCraft, open **Preferences > Plugins** and choose **Install plugin…**.
   2. Pick `chipcam-plugin.zip` from the unzipped download.
   3. On the confirmation screen, check the permissions and set the folder named `handoff` to `%LOCALAPPDATA%\ChipCAM\handoff` on Windows, `~/Library/Application Support/ChipCAM/handoff` on macOS or `~/.local/share/ChipCAM/handoff` on Linux (use the full path; create that folder if it isn't there; `install.sh` prints it), then confirm.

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

On macOS or Linux, download the newest build from [Platforms](#platforms), unpack it and run `./install.sh` again. On Windows:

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

On Windows, `cargo build --release` makes `target\release\chipcam.exe`. Linux and macOS need nothing extra. The SolidCraft plugin is built with `solidcraft-bridge/build.sh` (needs the `wasm32-unknown-unknown` target and `wasm-tools`).

How `solidcraft-cli` is found, in order: `--cli`, then `SOLIDCRAFT_CLI`, then `PATH`, then the usual SolidCraft install folders for your system (see [Platforms](#platforms)). `chipcam paths` shows the result.

## Automatic tool selection

ChipCAM picks the bit for each cut from the bits your tool library really has on your machine, following the usual shop convention. You set one thing per job, the **Material**; the rest is automatic.

- **Material** (Rules tab of the Tool Library pop-out): Plywood (the default), MDF, Melamine / particleboard, Hardwood, Softwood, or Plastic / acrylic. It is saved in the job's `.cam.json`. Between bits of the same size it prefers the right kind, read from the bit's name: a *downcut* or *compression* bit for plywood, MDF and melamine, an *upcut* for solid wood, an *O-flute* for plastic. Name your bits that way and the pick follows; with no clue in the names it takes the lowest tool number.
- **Which size**: the **1/4 in** bit is the primary: cut-outs and most pockets and dados. The **1/2 in** bit is used for a pocket wide enough for it (the 1/4 in then cleans what it leaves, as before). The **1/8 in** bit is used only when nothing bigger fits (small holes, narrow enclosed grooves) and for corner clean-up. **Open-edge rabbets** (a rabbet along the part's outer edge) overcut into the waste with the 1/4 in, never the 1/2 in. If your library has metric or other sizes, the bit nearest 1/4 in, 1/2 in and 1/8 in plays each role. Only plain flat end mills with a number on your machine are considered.
- **Change one cut**: on the **Operations** tab each operation shows **Tool: Auto (T2 1/4in) ▾**. Pick another flat end mill to use it for that cut; the toolpaths, the preview and the G-code follow. Pick **Auto** to go back. A bit that is too big for the cut is refused for it, with a warning. The choice is saved in the job's `.cam.json` (`tool_overrides`) and is lost if the cut's depth or automatic bit changes.
- **Manual**: on the Rules tab, **Tool choice** can be set to **Manual** to go back to choosing the cut-out tool and the pocket tools yourself (the pocket gets the biggest listed tool that fits, as in 0.5.1).

**Suggested feeds.** For each bit in use the Rules tab shows a cautious starting feed and speed for the material: feed = rpm × flutes × chip load, with the chip load scaled to the bit's diameter (for a 1/4 in two-flute bit, about 0.08 mm per tooth in plywood, 0.10 in MDF, 0.07 in melamine, 0.065 in hardwood, 0.09 in softwood and 0.06 in plastic; plastic runs at 12000 rpm, hardwood at 16000). They are **starting points, not tested settings**: nothing uses them unless you press **Use suggested feeds**, and a feed preset in your tool library for the material always wins. Watch the first cuts and adjust.

Rules are saved with the job, in the `<design>.cam.json` file next to the design. Jobs saved by earlier versions open as before (Plywood, automatic); the tool library file format is unchanged.

## Post processors

ChipCAM writes G-code for **Masso** (the default), **LinuxCNC**, **Mach3/Mach4**, **GRBL** and a **generic Fanuc-style** controller, or a custom post you define in a small JSON file. Pick one next to Export; it is saved in the job's `.cam.json`, and a job with no post is Masso.

> **Only the Masso post has been tested on a real machine.** The others follow each controller's documented conventions but need checking before cutting: run the G-code in a simulator or do an air cut first. Each non-Masso program says so at the top.

**Post options** (plain-English switches next to the picker): park the tool when done, return home, spindle warm-up, pause after a tool change, dust collector on/off (your M-code), coolant/mist, safe Z, line numbers, comments. Each post writes them in its own dialect and comments out anything its controller can't do.

The G-code is **readable by default**: a header (job, date, post, sheet size, material, tool list, estimated time), a heading before each tool change, a comment for each part and operation, and a footer. Switch on **Compact output** for very large files. Details, a sample, the custom post format and the `--post` command line flag are in [docs/post-processors.md](docs/post-processors.md).

## Tool libraries

ChipCAM uses one tool library, `chipcam-tools.json`, kept in ChipCAM's own data folder: `%LOCALAPPDATA%\ChipCAM\` on Windows, `~/Library/Application Support/ChipCAM/` on macOS, or `~/.local/share/ChipCAM/` on Linux. Nothing in the repository is anyone's personal library.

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
