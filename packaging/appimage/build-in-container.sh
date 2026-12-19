#!/usr/bin/env bash
# Runs inside the ubuntu:22.04 build container: packaging/build-appimage.sh starts it
# with the worktree mounted at /src. Produces /src/dist/Regente-x86_64.AppImage.
set -euo pipefail
src=/src
tools=$src/target/appimage/tools
out=$src/dist/Regente-x86_64.AppImage
cd "$src"

echo "==> cargo build --release (CARGO_TARGET_DIR=target/jammy)"
export CARGO_TARGET_DIR=$src/target/jammy
cargo build --release --locked -p regente
bin=$CARGO_TARGET_DIR/release/regente

# The AppDir and the extracted linuxdeploy live in the container and go away with it.
work=$(mktemp -d)
appdir=$work/Regente.AppDir

echo "==> AppDir"
install -Dm755 "$bin" "$appdir/usr/bin/regente"
sed 's|@BIN@/regente|regente|' packaging/regente.desktop > "$work/regente.desktop"
cp ui/icon.svg "$work/regente.svg"
# WebKit helpers at the same relative path, as Tauri does (plus the GPU process, which
# 2.50 has). Copied before linuxdeploy runs, so it deploys their dependencies too.
wk=/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1
for f in WebKitWebProcess WebKitNetworkProcess WebKitGPUProcess injected-bundle/libwebkit2gtkinjectedbundle.so; do
    install -Dm755 "$wk/$f" "$appdir$wk/$f"
done

echo "==> linuxdeploy + linuxdeploy-plugin-gtk"
sha256sum "$tools/linuxdeploy-x86_64.AppImage" "$tools/linuxdeploy-plugin-gtk.sh"
# A copy with the AppImage magic bytes zeroed (as Tauri does), so a binfmt handler
# registered on the host (AppImageLauncher) doesn't take over. It runs extracted, without
# FUSE, like --appimage-extract-and-run; extracting it also gives us its appimage plugin.
cp "$tools/linuxdeploy-x86_64.AppImage" "$work/linuxdeploy.AppImage"
dd if=/dev/zero bs=1 count=3 seek=8 conv=notrunc of="$work/linuxdeploy.AppImage" status=none
(cd "$work" && ./linuxdeploy.AppImage --appimage-extract >/dev/null)
linuxdeploy=$work/squashfs-root
export ARCH=x86_64
# the GTK plugin is found on PATH as linuxdeploy-plugin-gtk.sh
PATH=$tools:$PATH "$linuxdeploy/AppRun" --appdir "$appdir" \
    --executable "$appdir/usr/bin/regente" \
    --desktop-file "$work/regente.desktop" \
    --icon-file "$work/regente.svg" \
    --plugin gtk

echo "==> rpath of the ELF files in usr/lib subdirectories"
# linuxdeploy gives them $ORIGIN, but what they need is in usr/lib. Without this,
# WebKitWebProcess would load the system's libwebkit2gtk (another version, which can't
# talk to ours) or fail where there is none; same for the GTK and GIO modules. Tauri
# hides it with LD_LIBRARY_PATH in its AppRun; this keeps the environment clean.
find "$appdir/usr/lib" -mindepth 2 -type f | while read -r f; do
    file -b "$f" | grep -q '^ELF' || continue
    "$linuxdeploy/usr/bin/patchelf" --set-rpath "\$ORIGIN/$(realpath --relative-to="$(dirname "$f")" "$appdir/usr/lib")" "$f"
done
for f in WebKitWebProcess WebKitNetworkProcess WebKitGPUProcess; do
    found=$(ldd "$appdir$wk/$f" | sed -n 's/^[[:space:]]*libwebkit2gtk-4\.1\.so\.0 => \([^ ]*\) .*/\1/p')
    if [[ $(readlink -f "$found") != "$(readlink -f "$appdir/usr/lib/libwebkit2gtk-4.1.so.0")" ]]; then
        echo "erro: $f não acha a libwebkit2gtk do pacote (achou: ${found:-nada})" >&2
        exit 1
    fi
done

echo "==> AppRun"
# linuxdeploy wrote an AppRun that sources apprun-hooks/ and runs AppRun.wrapped (a
# symlink to the binary). Ours does both, but saves the user's environment first and
# only uses the hooks for the window.
rm -f "$appdir/AppRun" "$appdir/AppRun.wrapped"
install -m755 packaging/appimage/AppRun "$appdir/AppRun"
test -f "$appdir/apprun-hooks/linuxdeploy-plugin-gtk.sh"
# the plugin's sed: WebKit looks for its helpers relative to the working directory
grep -q '././/lib/x86_64-linux-gnu/webkit2gtk-4.1' "$appdir"/usr/lib/libwebkit2gtk-4.1.so.*

echo "==> AppImage"
mkdir -p "$(dirname "$out")"
rm -f "$out"
LDAI_OUTPUT=$out "$linuxdeploy/usr/bin/linuxdeploy-plugin-appimage" --appdir "$appdir"
ls -l "$out"
