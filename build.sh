#!/usr/bin/env bash
# Builds TinyBrowser with no extra Rust packages.
# Temporary files go in RAM, so only the finished app is saved here.
# Usage: RUSTC=/path/to/rustc bash build.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

RUSTC="${RUSTC:-rustc}"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/tinybrowser.XXXXXX")"
trap 'rm -r -- "${WORK:?}"' EXIT
export TMPDIR="$WORK"

echo "Testing..."
"$RUSTC" --edition 2021 --test -o "$WORK/tests" src/main.rs
"$WORK/tests" --quiet

# Arch and Debian use different version labels for curl's functions. Linking to an empty
# stand-in with no labels lets the same app use either one. It isn't part of the app.
mkdir "$WORK/link"
grep -oE 'fn curl_[a-z_]+' src/net.rs | sort -u | sed 's/^fn \(.*\)/void \1(void) {}/' > "$WORK/curl.c"
cc -shared -fPIC -Wl,-soname,libcurl.so.4 -o "$WORK/link/libcurl.so" "$WORK/curl.c"

echo "Building..."
"$RUSTC" --edition 2021 -C opt-level=s -C lto=fat -C codegen-units=1 -C panic=abort \
  -C strip=symbols -L "native=$WORK/link" -o "$WORK/tinybrowser" src/main.rs

# The font code depends on FreeType's memory layout, so compare it with the real headers.
cat > "$WORK/check.c" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include <ft2build.h>
#include FT_FREETYPE_H
int main(void) {
  printf("[%zu, %zu, %zu, %zu, %zu, %zu]\n",
    offsetof(FT_FaceRec, glyph), offsetof(FT_GlyphSlotRec, advance),
    offsetof(FT_GlyphSlotRec, bitmap.rows), offsetof(FT_GlyphSlotRec, bitmap.buffer),
    offsetof(FT_GlyphSlotRec, bitmap.pixel_mode), offsetof(FT_GlyphSlotRec, bitmap_left));
}
EOF
# shellcheck disable=SC2046
cc $(pkg-config --cflags freetype2) -o "$WORK/check" "$WORK/check.c"
if [ "$("$WORK/check")" != "$("$WORK/tinybrowser" --offsets)" ]; then
  echo "FreeType's layout doesn't match src/gfx.rs, so the app wasn't saved." >&2
  exit 1
fi

cp "$WORK/tinybrowser" ./tinybrowser
cmp "$WORK/tinybrowser" ./tinybrowser
echo "Done: $(du -h --apparent-size tinybrowser | cut -f1)"
