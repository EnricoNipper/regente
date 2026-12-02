#!/usr/bin/env bash
# Gera dist/regente_<versão>_amd64.deb com os três binários, o atalho do menu, o
# ícone e o serviço de usuário do daemon (desligado; ative com
# `systemctl --user enable --now regented`).
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
arch=$(dpkg --print-architecture)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT

cargo build --release
install -d "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" \
  "$root/usr/share/icons/hicolor/scalable/apps" "$root/usr/lib/systemd/user"
for b in regente regented regente-app; do
  install -m 755 "target/release/$b" "$root/usr/bin/$b"
done
install -m 644 ui/icon.svg "$root/usr/share/icons/hicolor/scalable/apps/regente.svg"
sed "s|@BIN@|/usr/bin|g" packaging/regente.desktop > "$root/usr/share/applications/regente.desktop"
sed "s|@BIN@|/usr/bin|g" packaging/regented.service > "$root/usr/lib/systemd/user/regented.service"
cat > "$root/DEBIAN/control" <<EOF
Package: regente
Version: $version
Architecture: $arch
Maintainer: Enrico Nipper
Depends: libgtk-3-0, libwebkit2gtk-4.1-0, git
Section: devel
Priority: optional
Description: Regente - seus agentes de código em canvas, mosaico ou colmeia
 Versão pessoal do Maestri para Linux: terminais com agentes, andares com
 worktree git, roles, fluxos fixos, portais e CLI compatível com o maestri.
EOF
mkdir -p dist
out="dist/regente_${version}_${arch}.deb"
dpkg-deb --root-owner-group --build "$root" "$out" >/dev/null
echo "$out"
