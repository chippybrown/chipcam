# Changelog

## Unreleased

- Public launch docs: README, CONTRIBUTING.md, funding link, complete Apache-2.0 license text, and third-party notices. Release archives now include LICENSE, LICENSE-MIT, LICENSE-APACHE, NOTICE and THIRD_PARTY_NOTICES.

## 0.6.0 - 2026-12-24

- ChipCAM now uses the same look as ChipCAD: milled-chip logo, blue brand, shared colours and type, icon toolbar, left dock and panel, dialogs, number fields, and Light / Dark / Slate Blue / System themes. Shared tokens live in `web/chip-theme.css` (see `docs/chip-theme.md`). CAM logic and G-code output are unchanged.
- **3D relief machining**: load an STL, 3MF or grayscale heightmap, place it on the stock, then Z-level or raster rough and ball-nose (or tapered ball-nose) finish with drop-cutter compensation. Clip to a rectangle or the relief outline, optional cut-out, toolpath preview, cut simulation and time estimate. Masso G-code ends with Z retract/home while the spindle still runs, then M5, G30 and M30. `chipcam relief [file]`.
- Tool Library pop-out: new **Tools** and **Rules** tabs; the cut rules moved out of the side panel into the Rules tab.
- README: project status note (early, few cuts tested, verify toolpaths and simulation before cutting).
- ChipCAM now runs on Linux and macOS as well as Windows. Releases build `ChipCAM-windows.zip`, `ChipCAM-linux-x86_64.tar.gz` and `ChipCAM-macos.zip` (universal, unsigned, not yet tested on real Mac hardware) on GitHub, each with `install.sh` (Linux and macOS) or `install.cmd` and the SolidCraft plugin. ChipCAM's data folder, the handoff folder and the `solidcraft-cli` search are now correct for each system (Linux: `~/.local/share/ChipCAM`, which replaces the earlier lowercase `chipcam` folder; macOS: `~/Library/Application Support/ChipCAM`; Windows is unchanged). New `chipcam paths` command. CI builds and tests on all three systems.
- **Post processors**: pick Masso (default, unchanged), LinuxCNC, Mach3/Mach4, GRBL or a generic Fanuc-style post next to Export, or define a custom post in a small `.post.json` file. Saved in the job's `.cam.json` (`machine.post`; a file with none is Masso). `chipcam export --post NAME`. Only Masso has been tested on a real machine: check the others before cutting. See docs/post-processors.md.
- **Post options**: park the tool, return home, spindle warm-up, pause after a tool change, dust collector, coolant/mist, safe Z, line numbers and comments, as plain-English switches saved per job.
- **Readable G-code** by default: header with job, date, post, sheet, material, tools and estimate; a heading before each tool change; a comment for each part and operation; a footer. **Compact output** gives the previous output.
- Fixed: the viewer reads `R` arcs and hand-changed tools.

- README and INSTALL.txt: new "Getting the SolidCraft plugin" instructions (install, approving the plugin's permissions, the ChipCAM button, manual install, troubleshooting). The download now includes `chipcam-plugin.zip` for approving the plugin through SolidCraft.

## 0.5.1 - 2026-12-13

- Tool Library: **Export** downloads `chipcam-tools.json`; **Import…** checks a JSON file, shows the tool count and a preview, and offers Merge or Replace. Fusion 360 tool library JSON exports are accepted too.
- With no tool library, ChipCAM starts on a built-in starter library of common inch and mm bits and offers "Import tool library".
- The tool library now lives in ChipCAM's own folder, `%LOCALAPPDATA%\ChipCAM\chipcam-tools.json`.
- The toolpath and nesting code is included in the repository, so a fresh clone builds.
- Windows download: `ChipCAM-windows.zip` with `install.cmd`.
