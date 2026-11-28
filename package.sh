#!/usr/bin/env bash
# Builds TinyBrowser and makes the Linux download in dist/.
# Usage: RUSTC=/path/to/rustc bash package.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
VERSION=0.1.0
NAME="TinyBrowser-$VERSION-linux-x86_64"
MAX_GLIBC=2.34

RUSTC="${RUSTC:-rustc}"
export RUSTC

# Rust's standard library is built into the app, so its licence notices must be included.
NOTICES="$("$RUSTC" --print sysroot)/share/doc/rust/COPYRIGHT-library.html"
if [ ! -s "$NOTICES" ]; then
  echo "Rust's licence notices weren't found at $NOTICES" >&2
  exit 1
fi

bash build.sh

# Stop if the app would only work on newer or similar systems. Weak symbols are optional.
symbols="$(readelf -W --dyn-syms tinybrowser)"
newest="$(grep -v ' WEAK ' <<<"$symbols" | grep -oE 'GLIBC_[0-9.]+' | sed 's/GLIBC_//' | sort -uV | tail -1)"
if [ "$(printf '%s\n' "$newest" "$MAX_GLIBC" | sort -V | tail -1)" != "$MAX_GLIBC" ]; then
  echo "The app needs glibc $newest, but the limit is $MAX_GLIBC." >&2
  exit 1
fi
if grep -qE 'curl_[a-z_]+@' <<<"$symbols" || readelf -V tinybrowser | grep -q 'GLIBC_ABI_'; then
  echo "The app depends on labels that some Linux systems don't have." >&2
  exit 1
fi
echo "Needs glibc $newest or newer"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tinybrowser-package.XXXXXX")"
trap 'rm -r -- "${WORK:?}"' EXIT
mkdir "$WORK/$NAME"
install -m 755 tinybrowser linux/install.sh "$WORK/$NAME/"
install -m 644 linux/tinybrowser.svg linux/README.txt LICENSE "$WORK/$NAME/"
install -m 644 "$NOTICES" "$WORK/$NAME/RUST-LICENSES.html"

mkdir -p dist
# Use a generic owner so the download doesn't include your username.
tar -C "$WORK" --sort=name --owner=0 --group=0 --numeric-owner -cf - "$NAME" | xz -9e > "$WORK/out.tar.xz"
cp "$WORK/out.tar.xz" "dist/$NAME.tar.xz"
cmp "$WORK/out.tar.xz" "dist/$NAME.tar.xz"
(cd dist && sha256sum "$NAME.tar.xz" > "$NAME.tar.xz.sha256")
echo "Made dist/$NAME.tar.xz ($(du -h --apparent-size "dist/$NAME.tar.xz" | cut -f1))"
