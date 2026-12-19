# Build environment for the Regente AppImage (see packaging/build-appimage.sh).
# Ubuntu 22.04 (glibc 2.35): the AppImage runs there and on newer distros.
# jammy-updates ships WebKitGTK 4.1 >= 2.40, needed by the webkit2gtk crate's `v2_40`.
FROM ubuntu:22.04

ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      build-essential pkg-config ca-certificates curl file dpkg-dev \
      libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev \
      librsvg2-dev glib-networking \
 && apt-get clean

# Rust via rustup, writable by any user: the build runs as the host user
# (`docker run --user`) so target/ and dist/ don't end up owned by root.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable \
 && chmod -R a+rwX "$RUSTUP_HOME" "$CARGO_HOME"
