#!/bin/bash
# Build Exam as an AppImage: one file that runs on most Linux systems.
#
#   tools/build-appimage.sh          → dist/Exam-<version>-x86_64.AppImage
#
# Needs: Rust, the GTK 4 development files, curl, rsvg-convert. The AppImage tools
# (linuxdeploy, its GTK plugin, appimagetool) are downloaded once into
# target/appimage-tools/.
#
# The AppImage carries GTK 4 and its libraries, but not glibc, so it runs on
# systems with the same or a newer glibc than the one it was built on. Build
# on the oldest distribution you want to support.
set -euo pipefail

APP_ID=io.github.patchon_t.Exam
ROOT=$(cd "$(dirname "$0")/.." && pwd)
ARCH=$(uname -m)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
TOOLS=$ROOT/target/appimage-tools
APPDIR=$ROOT/target/appimage/AppDir
OUT=$ROOT/dist/Exam-$VERSION-$ARCH.AppImage

# AppImages normally need FUSE. Where it is missing (containers, CI), run them unpacked.
if [ ! -e /dev/fuse ]; then export APPIMAGE_EXTRACT_AND_RUN=1; fi

fetch() { # url → file in $TOOLS
    local file
    file=$TOOLS/$(basename "$1")
    if [ ! -s "$file" ]; then
        echo "Downloading $(basename "$1")"
        curl -fsSL -o "$file.part" "$1"
        mv "$file.part" "$file"
        chmod +x "$file"
    fi
}
mkdir -p "$TOOLS"
fetch "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-$ARCH.AppImage"
fetch "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh"
fetch "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"

echo "Building Exam $VERSION"
(cd "$ROOT" && cargo build --release --locked)

rm -rf "$APPDIR"
install -Dm755 "$ROOT/target/release/exam" "$APPDIR/usr/bin/exam"
install -Dm644 "$ROOT/packaging/$APP_ID.desktop" "$APPDIR/usr/share/applications/$APP_ID.desktop"
install -Dm644 "$ROOT/packaging/$APP_ID.metainfo.xml" "$APPDIR/usr/share/metainfo/$APP_ID.metainfo.xml"
install -Dm644 "$ROOT/exam-gtk/data/icons/scalable/apps/$APP_ID.svg" \
    "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"

# AppImage launchers and file managers want a PNG icon (needs rsvg-convert, package librsvg2-bin).
PNG=$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_ID.png
mkdir -p "$(dirname "$PNG")"
rsvg-convert -w 256 -h 256 -o "$PNG" "$ROOT/exam-gtk/data/icons/scalable/apps/$APP_ID.svg"
cp "$PNG" "$APPDIR/$APP_ID.png"
ln -sf "$APP_ID.png" "$APPDIR/.DirIcon"

# Copy GTK 4 and every library Exam needs into the AppDir.
export DEPLOY_GTK_VERSION=4
(cd "$TOOLS" && PATH="$TOOLS:$PATH" ./linuxdeploy-"$ARCH".AppImage --appdir "$APPDIR" --plugin gtk \
    --desktop-file "$APPDIR/usr/share/applications/$APP_ID.desktop" \
    --icon-file "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg")

# The GTK plugin makes the app use X11 and a fixed Adwaita light/dark variant.
# Exam runs on Wayland too and picks light or dark from the desktop's setting,
# so let GTK choose the display, and keep Adwaita without a fixed variant.
HOOK=$APPDIR/apprun-hooks/linuxdeploy-plugin-gtk.sh
sed -i -e '/^export GDK_BACKEND=x11/d' \
    -e 's/^export GTK_THEME=.*/export GTK_THEME="${EXAM_GTK_THEME:-Adwaita}"/' "$HOOK"

mkdir -p "$(dirname "$OUT")"
rm -f "$OUT"
ARCH=$ARCH "$TOOLS/appimagetool-$ARCH.AppImage" --no-appstream "$APPDIR" "$OUT"
echo
echo "Done: $OUT ($(du -h "$OUT" | cut -f1))"
