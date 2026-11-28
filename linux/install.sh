#!/bin/sh
# Installs TinyBrowser for the current user. It doesn't need sudo.
#   sh install.sh               install or update
#   sh install.sh --uninstall   remove
set -eu

if [ "$(id -u)" = 0 ]; then
  echo "Please run this without sudo." >&2
  exit 1
fi
: "${HOME:?HOME is not set}"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$HOME/.local/bin/tinybrowser"
menu="$data/applications/tinybrowser.desktop"
icon="$data/icons/hicolor/scalable/apps/tinybrowser.svg"

refresh() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data/applications" >/dev/null 2>&1 || true
  fi
}

case "${1:-}" in
  "") ;;
  --uninstall)
    rm -f -- "${app:?}" "${menu:?}" "${icon:?}"
    refresh
    echo "TinyBrowser has been removed."
    exit 0 ;;
  *)
    echo "Usage: sh install.sh [--uninstall]" >&2
    exit 2 ;;
esac

cd "$(dirname "$0")"
if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
  echo "TinyBrowser needs 64-bit Linux on an Intel or AMD processor (x86_64)." >&2
  exit 1
fi

# --check loads the window without showing it, so it finds missing or incompatible parts.
if ! QT_QPA_PLATFORM=offscreen ./tinybrowser --check; then
  cat >&2 <<'HELP'

TinyBrowser can't start yet. It needs glibc 2.34 or newer and Qt 6 WebEngine:
  Arch:           sudo pacman -S --needed qt6-webengine
  Debian/Ubuntu:  sudo apt install libqt6webenginequick6 qml6-module-qtwebengine \
                    qml6-module-qtquick-controls qml6-module-qtquick-layouts \
                    qml6-module-qtquick-templates qml6-module-qtquick-window
  Fedora:         sudo dnf install qt6-qtwebengine
If it still doesn't work, your version of Qt may be too old for this download.
Install the packages for your system, then run this again. Nothing has been installed yet.
HELP
  exit 1
fi

mkdir -p "$(dirname "$app")" "$(dirname "$menu")" "$(dirname "$icon")"
install -m 755 tinybrowser "$app"
install -m 644 tinybrowser.svg "$icon"

# Escape characters that have a special meaning in a menu file's Exec line.
exec_path=$(printf '%s' "$app" | sed -e 's/[\\"`$]/\\\\&/g' -e 's/%/%%/g')
cat > "$menu" <<DESKTOP
[Desktop Entry]
Type=Application
Name=TinyBrowser
Comment=A small web browser
Exec="$exec_path"
Icon=tinybrowser
Terminal=false
Categories=Network;WebBrowser;
DESKTOP
chmod 644 "$menu"
refresh

echo "TinyBrowser is installed. Open it from your app menu, or run:"
echo "  $app"
