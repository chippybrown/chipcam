#!/usr/bin/env bash
# Builds one release download from an already-built program and plugin.
#
#   scripts/package.sh <windows|linux|macos> <chipcam binary> <plugin dir> <out dir>
#
# <plugin dir> holds the built plugin: chipcam/ (plugin.json, chipcam.wasm, icons/) and chipcam-plugin.zip.
# The asset names never carry a version, so releases/latest/download/<name> links keep working:
#   ChipCAM-windows.zip   ChipCAM-linux-x86_64.tar.gz   ChipCAM-macos.zip
set -euo pipefail

platform="${1:?platform: windows, linux or macos}"
bin="${2:?path to the chipcam binary}"
plugin="${3:?folder with chipcam/ and chipcam-plugin.zip}"
out="${4:?output folder}"

root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

case "$platform" in
  windows) dir=ChipCAM-windows; asset=ChipCAM-windows.zip ;;
  linux)   dir=ChipCAM-linux-x86_64; asset=ChipCAM-linux-x86_64.tar.gz ;;
  macos)   dir=ChipCAM-macos; asset=ChipCAM-macos.zip ;;
  *) echo "unknown platform $platform" >&2; exit 2 ;;
esac

stage="$work/$dir"
mkdir -p "$stage/plugin"
cp -R "$plugin/chipcam" "$stage/plugin/chipcam"
cp "$plugin/chipcam-plugin.zip" "$stage/chipcam-plugin.zip"
cp "$root/crates/cam-core/tests/fixtures/chipcam-tools-starter.json" "$stage/chipcam-tools-starter.json"

# License files ship in every download, including Windows.
cp "$root/LICENSE" "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$root/NOTICE" "$root/THIRD_PARTY_NOTICES" "$stage/"

case "$platform" in
  windows)
    cp "$bin" "$stage/chipcam.exe"
    cp "$root/scripts/windows/"{Launch-ChipCAM.cmd,ChipCAM-Watcher.vbs,install.cmd,INSTALL.txt} "$stage/"
    ;;
  linux|macos)
    cp "$bin" "$stage/chipcam"
    chmod 755 "$stage/chipcam"
    cp "$root/scripts/unix/install.sh" "$stage/install.sh"
    chmod 755 "$stage/install.sh"
    cp "$root/scripts/unix/INSTALL-$platform.txt" "$stage/INSTALL.txt"
    ;;
esac

rm -f "$out/$asset"
case "$asset" in
  *.zip)    (cd "$work" && zip -qrX "$out/$asset" "$dir") ;;
  *.tar.gz) tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner -czf "$out/$asset" "$dir" ;;
esac
echo "wrote $out/$asset"
