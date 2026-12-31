# Releasing ChipCAM

A release is a tag. GitHub Actions (`.github/workflows/release.yml`) builds everything and attaches it to the GitHub Release.

1. Bump the version in `Cargo.toml` (`[workspace.package]`), `solidcraft-bridge/Cargo.toml`, `solidcraft-bridge/plugin.json` and the version string in `solidcraft-bridge/src/lib.rs`. Update the lock files with a build (`cargo build --release` and, in `solidcraft-bridge/`, `cargo build --target wasm32-unknown-unknown`).
2. Move the "Unreleased" notes in `CHANGELOG.md` under a new heading `## X.Y.Z - YYYY-MM-DD`. The release notes are taken from that section.
3. Commit, push `main`, wait for the CI run to go green, then tag and push the tag:

   ```sh
   git tag -a vX.Y.Z -m "ChipCAM vX.Y.Z"
   git push origin vX.Y.Z
   ```

That is all. The workflow, on the tag:

- checks that the tag matches the version in `Cargo.toml` (`vX.Y.Z`, or `vX.Y.Z-rc1` for a pre-release);
- builds the SolidCraft plugin once (wasm), and the program for Windows (x86-64), Linux (x86-64) and macOS (aarch64 and x86_64, joined with `lipo` into one universal build and ad-hoc signed);
- packages `ChipCAM-windows.zip`, `ChipCAM-linux-x86_64.tar.gz` and `ChipCAM-macos.zip` with `scripts/package.sh`, each holding the program, its installer, the starter tool library, `plugin/chipcam/`, `chipcam-plugin.zip`, and the license files (`LICENSE`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `THIRD_PARTY_NOTICES`);
- creates the release (marked Latest; a tag with a `-` in it is a pre-release instead) and uploads the three downloads, `chipcam-plugin.zip` and `SHA256SUMS.txt`.

The asset names never carry a version, so `https://github.com/chippybrown/chipcam/releases/latest/download/<asset>` always gives the newest build. Don't rename them. If a build fails, fix it, delete the tag (`git push --delete origin vX.Y.Z` and `git tag -d vX.Y.Z`) and tag again. Re-running the failed jobs on the same tag also works.

## Trying the build without releasing

On GitHub, open **Actions > Release > Run workflow** and pick a branch. This does the whole build and packaging but publishes nothing; the downloads are kept for a week as the run's artifact `chipcam-release-files`.

## After a release

Check that the three `releases/latest/download/<asset>` links in the README download the new files. The macOS build can't be tested here (it has no Mac): note any report in the issues.

## By hand (only if Actions is unavailable)

`scripts/package.sh <windows|linux|macos> <chipcam binary> <plugin dir> <out dir>` makes one download from a built program and plugin; `solidcraft-bridge/build.sh` builds the plugin (`target/stage/chipcam` is the plugin folder, and `chipcam-plugin.zip` is that folder zipped). Create the release with `gh release create vX.Y.Z <files> --title "ChipCAM vX.Y.Z" --notes-file notes.md --latest`.
