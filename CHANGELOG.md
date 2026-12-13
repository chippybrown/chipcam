# Changelog

## Unreleased

- Tool Library pop-out: new **Tools** and **Rules** tabs; the cut rules moved out of the side panel into the Rules tab.
- README: project status note (early, few cuts tested, verify toolpaths and simulation before cutting).
- README and INSTALL.txt: new "Getting the SolidCraft plugin" instructions (install, approving the plugin's permissions, the ChipCAM button, manual install, troubleshooting). The download now includes `chipcam-plugin.zip` for approving the plugin through SolidCraft.

## 0.5.1 - 2026-12-13

- Tool Library: **Export** downloads `chipcam-tools.json`; **Import…** checks a JSON file, shows the tool count and a preview, and offers Merge or Replace. Fusion 360 tool library JSON exports are accepted too.
- With no tool library, ChipCAM starts on a built-in starter library of common inch and mm bits and offers "Import tool library".
- The tool library now lives in ChipCAM's own folder, `%LOCALAPPDATA%\ChipCAM\chipcam-tools.json`.
- The toolpath and nesting code is included in the repository, so a fresh clone builds.
- Windows download: `ChipCAM-windows.zip` with `install.cmd`.
