#!/usr/bin/env bash
# Runs smoke-test.sh in a clean ubuntu:22.04 container: no GTK, no WebKitGTK.
#
# Installed in the container:
#   - xvfb, xauth: the test's X server; procps: pgrep; git; ca-certificates: https
#   - libfontconfig1 libharfbuzz0b libfribidi0 libegl1 libgbm1: the only libraries the
#     AppImage needs from the system. They are on the AppImage excludelist (linuxdeploy
#     never bundles them: they must match the host's fonts setup and GPU drivers) and
#     come with any Ubuntu 22.04 desktop, but not with the bare Docker image.
#
# By default the AppImage runs extracted (APPIMAGE_EXTRACT_AND_RUN=1: no FUSE in the
# container). --fuse installs libfuse2 and gives the container /dev/fuse (needs
# CAP_SYS_ADMIN), so it mounts like on a desktop.
#
#   packaging/appimage/test-jammy.sh [--fuse] [dist/Regente-x86_64.AppImage]
set -euo pipefail
cd "$(dirname "$0")/../.."

fuse=0
if [[ ${1:-} == --fuse ]]; then
    fuse=1
    shift
fi
appimage=$(readlink -f "${1:-dist/Regente-x86_64.AppImage}")
pkgs="xvfb xauth procps git ca-certificates libfontconfig1 libharfbuzz0b libfribidi0 libegl1 libgbm1"
args=(--rm -v "$appimage:/opt/Regente-x86_64.AppImage:ro" -v "$PWD/packaging/appimage/smoke-test.sh:/opt/smoke-test.sh:ro")
if ((fuse)); then
    pkgs="$pkgs libfuse2"
    args+=(--device /dev/fuse --cap-add SYS_ADMIN --security-opt apparmor:unconfined)
else
    args+=(-e APPIMAGE_EXTRACT_AND_RUN=1)
fi

docker run "${args[@]}" ubuntu:22.04 bash -c "
    set -e
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends $pkgs > /dev/null
    echo \"== ubuntu \$(. /etc/os-release; echo \$VERSION_ID), glibc \$(ldd --version | head -1 | awk '{print \$NF}')\"
    echo \"== pacotes de GTK/WebKitGTK instalados: \$(dpkg -l | grep -cE 'libwebkit2gtk|libjavascriptcoregtk|libgtk-3-0' || true)\"
    cd /root
    /opt/smoke-test.sh /opt/Regente-x86_64.AppImage
"
