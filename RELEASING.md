# Releasing ChipCAM

1. Bump the version in `Cargo.toml` (`[workspace.package]`), `solidcraft-bridge/Cargo.toml`, `solidcraft-bridge/plugin.json` and the version string in `solidcraft-bridge/src/lib.rs`. Update lock files with a build.
2. Add an entry for the new version at the top of `CHANGELOG.md`.
3. Commit, then tag: `git tag -a vX.Y.Z -m "ChipCAM vX.Y.Z"` and push `main` and the tag.
4. Build the Windows exe (target `x86_64-pc-windows-gnu`, with path remapping so no build paths end up in it) and the plugin (`solidcraft-bridge/build.sh`).
5. Make `ChipCAM-windows.zip` with the same layout as the last release: `chipcam.exe`, the launcher and watcher scripts, `plugin/chipcam/` (plugin.json, chipcam.wasm, icons), `chipcam-tools-starter.json`, `install.cmd` and `INSTALL.txt`. The asset name is always `ChipCAM-windows.zip`, with no version in it, so the README download link keeps working.
6. Create the release, marked latest:

   ```sh
   gh release create vX.Y.Z ChipCAM-windows.zip --repo chippybrown/chipcam --title "ChipCAM vX.Y.Z" --notes-file notes.md --latest
   ```

7. Check that https://github.com/chippybrown/chipcam/releases/latest/download/ChipCAM-windows.zip downloads the new zip.
