#!/bin/sh
# ChipCAM installer for Linux and macOS. Run it from the unpacked download:
#
#   ./install.sh [--no-plugin] [--no-launcher] [--autostart] [--launcher-dir DIR] [--plugins-dir DIR]
#
# What it does (nothing outside your home folder, no sudo):
#   - copies chipcam into ChipCAM's data folder (an old copy is kept as chipcam.prev)
#   - puts a starter tool library there as chipcam-tools-starter.json
#   - links chipcam into ~/.local/bin so you can type "chipcam"   (skip with --no-launcher)
#   - copies the SolidCraft plugin into SolidCraft's plugins folder (skip with --no-plugin)
#   - with --autostart, starts "chipcam --watch" at login, so SolidCraft's ChipCAM button always has something to talk to
# It never creates, replaces or edits your own tool library, chipcam-tools.json.
set -eu

PLUGIN=1
LAUNCHER=1
AUTOSTART=0
LAUNCHER_DIR="${HOME}/.local/bin"
PLUGINS_DIR=""

while [ $# -gt 0 ]; do
  case "$1" in
    --no-plugin) PLUGIN=0 ;;
    --no-launcher) LAUNCHER=0 ;;
    --autostart) AUTOSTART=1 ;;
    --launcher-dir) shift; LAUNCHER_DIR="${1:?--launcher-dir needs a folder}" ;;
    --plugins-dir) shift; PLUGINS_DIR="${1:?--plugins-dir needs a folder}" ;;
    -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "install.sh: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done

HERE=$(cd "$(dirname "$0")" && pwd)
OS="${CHIPCAM_OS:-$(uname -s)}"

case "$OS" in
  Darwin)
    APP="${HOME}/Library/Application Support/ChipCAM"
    SC_PLUGINS="${HOME}/Library/Application Support/SolidCraft/plugins"
    ;;
  Linux)
    case "${XDG_DATA_HOME:-}" in
      /*) DATA="$XDG_DATA_HOME" ;;
      *) DATA="${HOME}/.local/share" ;;
    esac
    APP="${DATA}/ChipCAM"
    SC_PLUGINS="${DATA}/solidcraft/plugins"
    ;;
  *) echo "install.sh: $OS is not supported (Linux and macOS only; Windows uses install.cmd)." >&2; exit 1 ;;
esac
[ -n "$PLUGINS_DIR" ] && SC_PLUGINS="$PLUGINS_DIR"

[ -f "$HERE/chipcam" ] || { echo "install.sh: chipcam is not next to this script. Run it from the unpacked download." >&2; exit 1; }

echo "Installing ChipCAM to $APP"
mkdir -p "$APP/handoff"
if [ -f "$APP/chipcam" ]; then cp -f "$APP/chipcam" "$APP/chipcam.prev"; fi
# Write to a new name and rename, so a running ChipCAM is replaced cleanly.
cp -f "$HERE/chipcam" "$APP/chipcam.new"
chmod 755 "$APP/chipcam.new"
if [ "$OS" = "Darwin" ]; then
  # The download is unsigned, so macOS marks it as quarantined. Clear that on the installed copy.
  xattr -dr com.apple.quarantine "$APP/chipcam.new" 2>/dev/null || true
fi
mv -f "$APP/chipcam.new" "$APP/chipcam"

# The starter library is only a sample. chipcam-tools.json (your library) is never touched.
[ -f "$HERE/chipcam-tools-starter.json" ] && cp -f "$HERE/chipcam-tools-starter.json" "$APP/chipcam-tools-starter.json"

if [ "$LAUNCHER" = 1 ]; then
  mkdir -p "$LAUNCHER_DIR"
  ln -sf "$APP/chipcam" "$LAUNCHER_DIR/chipcam"
  echo "Linked $LAUNCHER_DIR/chipcam"
  case ":${PATH}:" in
    *":$LAUNCHER_DIR:"*) ;;
    *) echo "  Note: $LAUNCHER_DIR is not on your PATH. Add it, or run $APP/chipcam directly." ;;
  esac
fi

if [ "$PLUGIN" = 1 ]; then
  if [ -d "$HERE/plugin/chipcam" ]; then
    if pgrep -x solidcraft >/dev/null 2>&1 || pgrep -x SolidCraft >/dev/null 2>&1; then
      echo "  SolidCraft is running. Restart it fully afterwards so it loads the plugin."
    fi
    echo "Installing the SolidCraft plugin to $SC_PLUGINS/chipcam"
    mkdir -p "$SC_PLUGINS/chipcam/icons"
    cp -f "$HERE/plugin/chipcam/plugin.json" "$SC_PLUGINS/chipcam/plugin.json"
    cp -f "$HERE/plugin/chipcam/chipcam.wasm" "$SC_PLUGINS/chipcam/chipcam.wasm"
    cp -f "$HERE/plugin/chipcam/icons/"* "$SC_PLUGINS/chipcam/icons/"
  else
    echo "No plugin folder next to install.sh; skipping the plugin."
  fi
fi

if [ "$AUTOSTART" = 1 ]; then
  if [ "$OS" = "Darwin" ]; then
    PL="${HOME}/Library/LaunchAgents/io.github.chippybrown.chipcam.plist"
    mkdir -p "${HOME}/Library/LaunchAgents"
    cat > "$PL" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>io.github.chippybrown.chipcam</string>
<key>ProgramArguments</key><array><string>$APP/chipcam</string><string>--watch</string><string>--no-open</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
</dict></plist>
EOF
    echo "Autostart: wrote $PL. It starts at your next login; to start it now run:"
    echo "  launchctl bootstrap gui/\$(id -u) \"$PL\""
  else
    AD="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
    mkdir -p "$AD"
    cat > "$AD/chipcam-watcher.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=ChipCAM watcher
Comment=Receives designs sent from SolidCraft's ChipCAM button
Exec="$APP/chipcam" --watch --no-open
Terminal=false
EOF
    echo "Autostart: wrote $AD/chipcam-watcher.desktop. It starts at your next login."
  fi
fi

echo
echo "Done."
echo "  Open a design:     $APP/chipcam \"My Design.sc\""
echo "  Or wait for the ChipCAM button in SolidCraft:  $APP/chipcam --watch"
echo "  Where ChipCAM looks for files:  $APP/chipcam paths"
if [ "$PLUGIN" = 1 ]; then
  echo "  Last step for the plugin: in SolidCraft, Preferences > Plugins > Install plugin..., pick"
  echo "  chipcam-plugin.zip from this download and set its 'handoff' folder to:"
  echo "    $APP/handoff"
fi
