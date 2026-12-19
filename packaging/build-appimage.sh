#!/usr/bin/env bash
# Builds dist/Regente-x86_64.AppImage: a single file that runs on Ubuntu 22.04 and
# newer distros without GTK or WebKitGTK installed (download, chmod +x, run).
#
# Everything runs in Docker (ubuntu:22.04, glibc 2.35), as the current user:
#   1. image regente-appimage-build:22.04 (packaging/appimage/Dockerfile): Rust + -dev libs
#   2. cargo build --release with CARGO_TARGET_DIR=target/jammy (apart from the host build),
#      reusing ~/.cargo/registry
#   3. linuxdeploy + linuxdeploy-plugin-gtk (Tauri's builds) gather the libraries, GTK
#      modules and WebKit helpers into an AppDir; packaging/appimage/AppRun replaces the
#      generated AppRun; the appimage plugin bundled with linuxdeploy writes the AppImage
#      (packaging/appimage/build-in-container.sh).
# The tools are cached in target/appimage/tools and checked against the SHA-256 below.
set -euo pipefail
cd "$(dirname "$0")/.."

image=regente-appimage-build:22.04
tools=target/appimage/tools
out=dist/Regente-x86_64.AppImage

# To update a tool: delete it from target/appimage/tools, run again, review the new
# download and put its SHA-256 here.
linuxdeploy_url=https://github.com/tauri-apps/binary-releases/releases/download/linuxdeploy/linuxdeploy-x86_64.AppImage
linuxdeploy_sha256=e762bea85c8eb0d4b3508d46e5c1f037f717d0f9303ae3b4aafc8b04991fa1ef
gtk_plugin_url=https://raw.githubusercontent.com/tauri-apps/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh
gtk_plugin_sha256=7804c9eef13e59bf2783aad9882ef9db8f3f3f9e8d631874b1d348d550a3693f

fetch() {
    local url=$1 file=$2 sum=$3
    if [[ ! -f $file ]]; then
        echo "==> baixando $(basename "$file")"
        curl -fL --retry 3 -o "$file.part" "$url"
        mv "$file.part" "$file"
    fi
    if ! echo "$sum  $file" | sha256sum --check --quiet -; then
        echo "erro: $file não tem o SHA-256 esperado ($sum)." >&2
        echo "Se a versão nova for esperada, revise o arquivo e atualize o hash em $0." >&2
        exit 1
    fi
    chmod +x "$file"
}

command -v docker >/dev/null || { echo "erro: precisa do Docker" >&2; exit 1; }
mkdir -p "$tools" target/jammy dist
fetch "$linuxdeploy_url" "$tools/linuxdeploy-x86_64.AppImage" "$linuxdeploy_sha256"
fetch "$gtk_plugin_url" "$tools/linuxdeploy-plugin-gtk.sh" "$gtk_plugin_sha256"

echo "==> imagem $image"
docker build -t "$image" packaging/appimage

registry="${CARGO_HOME:-$HOME/.cargo}/registry"
mkdir -p "$registry"
docker run --rm \
    --user "$(id -u):$(id -g)" \
    -e HOME=/tmp \
    -v "$PWD:/src" \
    -v "$registry:/usr/local/cargo/registry" \
    -w /src \
    "$image" bash packaging/appimage/build-in-container.sh

echo "$out ($(du -h "$out" | cut -f1))"
