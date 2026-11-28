#!/usr/bin/env bash
# Builds and checks TinyBrowser. Temporary files go in /tmp.
# Usage: RUSTC=/path/to/rustc bash build.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tinybrowser.XXXXXX")"
trap 'rm -r -- "${WORK:?}"' EXIT
export TMPDIR="$WORK"

# shellcheck disable=SC2046
c++ -std=c++17 -Os -fPIC $(pkg-config --cflags Qt6WebEngineQuick) -c src/qt.cpp -o "$WORK/qt.o"
"${RUSTC:-rustc}" --edition 2021 -C opt-level=s -C lto=fat -C codegen-units=1 -C panic=abort \
  -C strip=symbols -C link-arg="$WORK/qt.o" \
  -C link-args="$(pkg-config --libs Qt6WebEngineQuick) -lstdc++" \
  -o "$WORK/tinybrowser" src/main.rs
QT_QPA_PLATFORM=offscreen "$WORK/tinybrowser" --check

cp "$WORK/tinybrowser" ./tinybrowser
cmp "$WORK/tinybrowser" ./tinybrowser
echo "Done: $(du -h --apparent-size tinybrowser | cut -f1)"
