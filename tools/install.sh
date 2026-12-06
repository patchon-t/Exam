#!/bin/sh
# Install Exam for the current user (no root needed).
#
#   tools/install.sh            build and install into ~/.local
#   tools/install.sh --default  also make Exam the default app for .xlsx files
#   tools/install.sh --uninstall
#
# PREFIX changes where it goes, for example: PREFIX=/usr/local sudo -E tools/install.sh
set -eu

APP_ID=io.github.patchon_t.Exam
XLSX=application/vnd.openxmlformats-officedocument.spreadsheetml.sheet
PREFIX=${PREFIX:-$HOME/.local}
ROOT=$(cd "$(dirname "$0")/.." && pwd)

BIN=$PREFIX/bin/exam
DESKTOP=$PREFIX/share/applications/$APP_ID.desktop
ICON=$PREFIX/share/icons/hicolor/scalable/apps/$APP_ID.svg

refresh() {
    command -v update-desktop-database >/dev/null && update-desktop-database -q "$PREFIX/share/applications" || true
    command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true
}

case "${1:-}" in
--uninstall)
    rm -f "$BIN" "$DESKTOP" "$ICON"
    refresh
    echo "Exam removed from $PREFIX"
    exit 0
    ;;
"" | --default) ;;
*)
    echo "Usage: $0 [--default | --uninstall]" >&2
    exit 2
    ;;
esac

(cd "$ROOT" && cargo build --release)
install -Dm755 "$ROOT/target/release/exam" "$BIN"
mkdir -p "$(dirname "$DESKTOP")"
# Point the menu entry at the installed binary, so it works even if $PREFIX/bin is not on PATH.
sed "s|^Exec=exam|Exec=$BIN|" "$ROOT/packaging/$APP_ID.desktop" >"$DESKTOP"
chmod 644 "$DESKTOP"
install -Dm644 "$ROOT/exam-gtk/data/icons/scalable/apps/$APP_ID.svg" "$ICON"
refresh
echo "Exam installed in $PREFIX"

case ":$PATH:" in
*":$PREFIX/bin:"*) ;;
*) echo "Note: $PREFIX/bin is not on your PATH, so type the full path to run exam in a terminal." ;;
esac

if [ "${1:-}" = "--default" ]; then
    if ! command -v xdg-mime >/dev/null; then
        echo "xdg-mime was not found (package xdg-utils), so Exam was not made the default." >&2
        exit 1
    fi
    xdg-mime default "$APP_ID.desktop" "$XLSX"
    echo "Exam is now the default app for .xlsx files."
fi
