#!/bin/sh
# Cross-build KnobMan-RS for Windows from Linux, without root.
#
# Uses a system mingw if present; otherwise (Fedora-like) downloads the
# mingw64 rpms with `dnf download` and extracts them user-space into
# ~/.cache/knobman-rs/mingw-root (no system install).
#
# Output: target/x86_64-pc-windows-gnu/release/{knobman,knobman-gui}.exe
# (no embedded icon in cross-builds; native Windows builds embed it)
set -e

if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
    GCC="$(command -v x86_64-w64-mingw32-gcc)"
    export PATH="$(dirname "$GCC"):$PATH"
else
    CACHE="$HOME/.cache/knobman-rs"
    ROOT="$CACHE/mingw-root"
    GCC="$ROOT/usr/bin/x86_64-w64-mingw32-gcc"
    if [ ! -x "$GCC" ]; then
        command -v dnf >/dev/null 2>&1 || {
            echo "need mingw-w64 gcc on PATH, or dnf to fetch it user-space" >&2
            exit 1
        }
        mkdir -p "$CACHE/mingw-rpms" "$ROOT"
        dnf download --resolve --destdir "$CACHE/mingw-rpms" mingw64-gcc
        (cd "$ROOT" && for r in "$CACHE"/mingw-rpms/*.rpm; do
            rpm2cpio "$r" | cpio -idm --quiet
        done)
    fi
    export PATH="$ROOT/usr/bin:$PATH"
fi

rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$GCC"
exec cargo build --release --target x86_64-pc-windows-gnu "$@"
