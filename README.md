# ChipCAM

<p align="center">
  <a href="https://github.com/chippybrown/chipcam/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/chippybrown/chipcam?style=for-the-badge&logo=github&label=Latest%20release"></a>
  <a href="LICENSE"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue?style=for-the-badge"></a>
  <img alt="Built with Rust" src="https://img.shields.io/badge/Built%20with-Rust-orange?style=for-the-badge&logo=rust&logoColor=white">
  <a href="https://github.com/chippybrown/chipcad"><img alt="Pairs with ChipCAD" src="https://img.shields.io/badge/Pairs%20with-ChipCAD-6f42c1?style=for-the-badge"></a>
</p>

<p align="center">
  <b><a href="https://github.com/chippybrown/chipcam/releases/latest">⬇️ Download the latest ChipCAM</a></b>
  &nbsp;·&nbsp;
  <a href="#build-and-run">Build from source</a>
  &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contribute / fork</a>
</p>

**Free, open-source 2.5D CAM and sheet nesting for CNC routers.** ChipCAM takes a furniture or cabinet design, pulls the parts apart, nests them on plywood sheets, writes the toolpaths and G-code, and lets you watch the cut in 3D before the router ever moves.

ChipCAM works with designs from:

- **[SolidCraft](https://solidcraft.app):** open a `.sc` design directly, or send it from SolidCraft with the **ChipCAM** plugin button. Your design file is never changed.
- **[ChipCAD](https://github.com/chippybrown/chipcad):** our free, open-source 3D CAD app for makers and CNC woodworking, part of the same family of Cormeg open-source shop software. See [Using ChipCAM with ChipCAD](#using-chipcam-with-chipcad).
- **Standalone:** ChipCAM is its own program with its own browser UI (`http://127.0.0.1:7842`) and a headless `chipcam export` command, so you don't need either CAD app open to nest, preview, simulate or post G-code for a design it has imported.

ChipCAM runs locally on **Windows, macOS and Linux**. No account, no subscription, no paywall.

Your design is never changed. ChipCAM reads the `.sc` file through `solidcraft-cli` and does not save to it. All CAM work goes into a companion file next to the design, `<design>.cam.json`. That file holds sheet layout, rotations, flips, excluded parts, feeds, the post processor and machine settings. When you change the design and re-import, your layout and tooling stay in place, because they are keyed by part name.

> **Project status:** ChipCAM is early. It has been tested on only a few cuts so far, and features are being added as we build our own cabinets. Always check the toolpaths and the simulation before cutting.

## Free to use

ChipCAM is free to download, use, study, modify and fork. The source is in this repository. There is no account, subscription or paywall, and donations never unlock features.

The software is provided **AS IS**, without warranty of any kind, express or implied. See [License](#license).

## CNC safety

ChipCAM writes toolpaths and G-code for CNC machines. A wrong path can damage the machine, the work, or injure you.

- The software is provided **AS IS**, with no warranty.
- Always verify the toolpaths and the simulation before cutting.
- Air-cut first: run the program clear of the work before you cut material.
- **You are responsible for machine safety**, including workholding, feeds, speeds, and the G-code you run.

Only the Masso post has been tested on a real machine. Check every other post in a simulator or with an air cut first.

![Nested 48x96 sheet layout](docs/screenshots/01-sheet-layout.png)
![Toolpaths, iso view](docs/screenshots/02-toolpaths-iso.png)
![Cut simulation](docs/screenshots/03-simulation.png)
![Tool library, Tools tab](docs/screenshots/04-tool-library.png)
![Tool library, Rules tab](docs/screenshots/05-tool-rules.png)
![Relief toolpaths, iso view](docs/screenshots/06-relief-toolpaths-iso.png)
![Relief cut simulation](docs/screenshots/09-relief-simulation-done.png)

## Highlights

- **48×96 sheet nesting:** auto-nest by thickness onto 48×96 sheets (or any sheet size). Drag parts, rotate them in 90° steps (**R**), flip them (**F**), exclude them (**X**) and move them between sheets.
- **3D cut simulation:** a material-removal height map carved by the posted G-code, with Play/Pause/Scrub/Speed and readouts for tool, XYZ, feed, operation, depth and time. The sim reads back the exact file that gets exported.
- **Tool library:** a pop-out with **Tools** (your bits, with Import and Export, including Fusion 360 tool library JSON) and **Rules** (automatic tool choice per cut type), plus a built-in starter library.
- **Selectable post processors:** **Masso** (default), **LinuxCNC**, **Mach3/Mach4**, **GRBL**, **generic Fanuc-style**, or a **custom** post defined in a small `.post.json` file. Readable G-code by default.
- **Smart feature recognition:** dados, rabbets and grooves sorted by depth and width, largest fitting tool first, rest machining for corners the big bit can't reach, and profile cut-outs with tabs.
- **3D relief:** load an STL, 3MF or grayscale heightmap, rough and finish with a ball-nose or tapered ball-nose, preview, simulate and export Masso G-code.

## Platforms

ChipCAM runs on Windows, macOS and Linux, wherever SolidCraft runs. SolidCraft is released for all three ([its downloads](https://github.com/tangency-labs/solidcraft/blob/main/docs/downloads.md)), and so is `solidcraft-cli`, which ChipCAM uses to read your designs. The SolidCraft plugin is WebAssembly, so the same plugin works everywhere.

| System | Download (always the newest release) | Install |
| --- | --- | --- |
| Windows (x86-64) | [ChipCAM-windows.zip](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-windows.zip) | Close SolidCraft, unzip, run `install.cmd` |
| macOS (Apple silicon and Intel, one universal build) | [ChipCAM-macos.zip](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-macos.zip) | Unzip, clear the quarantine flag (below), run `./install.sh` |
| Linux (x86-64, built on Ubuntu 22.04, so glibc 2.35 or newer) | [ChipCAM-linux-x86_64.tar.gz](https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-linux-x86_64.tar.gz) | `tar xzf ChipCAM-linux-x86_64.tar.gz`, then `./install.sh` in the new folder |

The SolidCraft plugin is also available on its own: [chipcam-plugin.zip](https://github.com/chippybrown/chipcam/releases/latest/download/chipcam-plugin.zip). Every download has the same name in every release, so these links always give the newest one. Checksums are in `SHA256SUMS.txt` on the [release page](https://github.com/chippybrown/chipcam/releases/latest). The latest published release is **v0.6.0**, which includes the Windows, macOS and Linux packages.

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

## Using ChipCAM with ChipCAD

[ChipCAD](https://github.com/chippybrown/chipcad) is our free, open-source 3D CAD app: SketchUp-style Push/Pull modeling on a real B-Rep kernel, Parts & Subparts, dogbone joinery, drawing sheets and cut lists.

- ChipCAD's **I/O & Sheets → Export** menu offers **STEP (.step) — CAD / ChipCAM**, plus DXF and SVG for 2D work.
- **Today, ChipCAM imports SolidCraft `.sc` designs** (through `solidcraft-cli`). Reading ChipCAD projects or STEP files directly is planned, not built yet. If you'd like to help build that bridge, see [CONTRIBUTING.md](CONTRIBUTING.md).

## What v1 does (2.5D sheet goods)

- **Import**: reads every solid body in a `.sc` design, including faces, edges, meshes and thicknesses. Flat panels are recognised, and each one is turned machined side up with its long axis along Y.
- **Feature recognition**: sorts dado, rabbet and groove floors by depth and inscribed width. Then:
  - each floor gets the largest tool that fits;
  - rest machining sends the corners and narrow grooves the big bit can't reach to the next smaller bit (for example a ¼" rabbet with a ⅛" back groove);
  - cut-outs are profiled with tabs.
- **Nesting**: auto-nest by thickness onto 48×96 sheets (or any size), using ChipCAM's sheet planner. You can drag parts, rotate them in 90° steps (**R**), flip them (**F**), exclude them (**X**) and move them between sheets.
- **G-code**: writes one file per sheet, small tools first, with pockets, profiles, ramps, tabs and time estimates. The post processor decides the dialect: Masso by default (`T# M6` ATC tool changes, spindle-up dwell, G28 homing), or LinuxCNC, Mach3/4, GRBL, Fanuc-style or custom.
- **Fusion-style preview**:
  - green: cutting
  - orange: ramps
  - red: plunges and retracts
  - yellow dashed: rapids
  - markers: tabs
- **Live simulation**: a material-removal height map carved by the posted G-code, with Play/Pause/Scrub/Speed and readouts for tool, XYZ, feed, operation, depth and time. The sim reads back the exact file that gets exported, so you see what the machine will do.
- **3D relief**: **Relief** loads an STL, 3MF or grayscale heightmap onto a stock of chosen size. Rough with a flat or ball mill (Z-level or raster, stepdown, stepover, leave-stock), finish with a ball-nose or tapered ball-nose at 0/45/90° plus an optional cross pass, clip to the outline or a rectangle, and optionally cut the panel out. Preview, simulate, and export Masso G-code.
- **Checks**: warnings for overlapping parts, parts off the sheet or too close to its edge, flipped parts losing their pockets, and missing tools.

## Credits

ChipCAM's toolpath engine and sheet-nesting code are adapted from earlier open-source projects. See [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES) for the credits and licenses, including Carvepath (CAMCarve), Sheet Arrange, SolidCraft's plugin interface and three.js.

## Layout

```
crates/cam-core     library: import, part recognition, layout model (.cam.json), rest machining,
                    toolpath solve + post processors, G-code parser for the preview/sim
crates/cam-server   the chipcam binary: tiny std-only HTTP server on 127.0.0.1:7842 with the
                    web UI embedded, plus headless "export", "capture", "relief" and "paths"
web/                Three.js UI (no build step): index.html, chip-theme.css, style.css, icons.js,
                    app.js, sim.js
examples/           dado-box-16x16.sc test design
scripts/smoke.py    headless browser check (zero console errors + screenshots)
solidcraft-bridge/  "ChipCAM" ribbon-button plugin for SolidCraft
vendor/             vendored toolpath engine and sheet nesting (see NOTICE)
docs/               architecture.md, cam-json.md, post-processors.md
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
git clone https://github.com/chippybrown/chipcam.git
cd chipcam
cargo build --release
cargo test --release
# GUI: opens http://127.0.0.1:7842 in your browser
target/release/chipcam "My Cabinet.sc"
# Headless: write one .nc per sheet next to the design (or --out DIR)
target/release/chipcam export "My Cabinet.sc" --out nc/
# 3D relief: sample panel, or an STL / 3MF / grayscale heightmap
target/release/chipcam relief --out relief.nc
target/release/chipcam relief panel.stl --out relief.nc
```

On Windows, `cargo build --release` makes `target\release\chipcam.exe`. Linux and macOS need nothing extra. The SolidCraft plugin is built with `solidcraft-bridge/build.sh` (needs the `wasm32-unknown-unknown` target and `wasm-tools`).

How `solidcraft-cli` is found, in order: `--cli`, then `SOLIDCRAFT_CLI`, then `PATH`, then the usual SolidCraft install folders for your system (see [Platforms](#platforms)). `chipcam paths` shows the result.

## Automatic tool selection

ChipCAM picks the best tool for each cut automatically, to speed up CAM setup. For pockets, dados and rabbets it uses the biggest allowed flat end mill that fits, and clears corners the big bit can't reach with the next smaller one. The cut-out tool and the pocket tools it may choose from are set on the **Rules** tab of the Tool Library pop-out, where you can override the choice for each type of cut. The Tool Library pop-out has two tabs: **Tools** (the bits, with Import and Export) and **Rules**.

Rules are saved with the job, in the `<design>.cam.json` file next to the design, as before. The tool library file format is unchanged.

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

## Contributing and Forking

**Forks are welcome.** ChipCAM is MIT OR Apache-2.0. Fork it, adapt it to your machine, and send useful changes back as pull requests.

- Read **[CONTRIBUTING.md](CONTRIBUTING.md)**, including a guide to **adding a post processor for your CNC controller**.
- Ran a post on your machine? Tell us how it went in an [issue](https://github.com/chippybrown/chipcam/issues). Only the Masso post has been tested on a real machine so far.
- New here? Look for issues labeled [`good first issue`](https://github.com/chippybrown/chipcam/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22).

## Support the Project

ChipCAM is **100% free and open-source, forever**, with no paywalls. If it helps your shop, starring the repo, sharing your cuts and reporting what worked on your machine all help. [Donate with PayPal](https://www.paypal.me/cormegbuilds). Donations help keep ChipCAM going.

## Contact

Bug reports, machine results and feature ideas go to [GitHub Issues](https://github.com/chippybrown/chipcam/issues). For sales, write to [sales@cormeg.com](mailto:sales@cormeg.com).

## Roadmap

1. **ChipCAM** button in SolidCraft, through `solidcraft-bridge/`.
   - Direct import of **ChipCAD** projects / STEP exports.
2. Drill and boring operations, V-carve and chamfer, and an inside-corner dogbone option.
3. Toolpaths along the part edge for labels and engraving.
4. 3D reliefs: STL/3MF or heightmap, Z-level or raster roughing, drop-cutter finishing, Masso G-code. **Shipped in v0.6.0.**
5. 4th-axis rotary: wrapped and indexed toolpaths for cylinders and turned parts.
6. Laser and plasma posts for the same nesting: kerf compensation, lead-ins, pierce delays, THC.

Built for a Masso G3 5×10 router with a 16-tool ATC, but the post and the machine settings live in `.cam.json`.

## License

Dual-licensed under MIT or Apache-2.0, at your option. See [LICENSE](LICENSE), [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE), [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES) for third-party credits.
