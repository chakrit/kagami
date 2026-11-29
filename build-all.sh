#!/bin/sh
# Cross-build kagami's release binaries into target/dist/, with a SHA256SUMS file.
#
# Runs on a macOS host: the *-apple-darwin targets need Apple's toolchain. Needs
# cargo-zigbuild and zig 0.14.x or 0.15.2 (zig 0.16 breaks `ring`:
# rust-cross/cargo-zigbuild#433). The release process is docs/spec/release.md.
set -eu

DARWIN_TARGETS="aarch64-apple-darwin x86_64-apple-darwin"
ZIG_TARGETS="aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu
aarch64-unknown-linux-musl x86_64-unknown-linux-musl x86_64-pc-windows-gnu"
OUTDIR=target/dist
BUILDDIR="${CARGO_TARGET_DIR:-target}"

if [ "$(uname -s)" != Darwin ]; then
  echo "Error: build-all.sh needs a macOS host." >&2
  exit 1
fi

# shellcheck disable=SC2086 # the target lists split on whitespace on purpose
rustup target add $DARWIN_TARGETS $ZIG_TARGETS

darwin_flags=""
for target in $DARWIN_TARGETS; do
  darwin_flags="$darwin_flags --target $target"
done
zig_flags=""
for target in $ZIG_TARGETS; do
  zig_flags="$zig_flags --target $target"
done

# Zig cannot resolve Apple frameworks through SDKROOT, so it never sees one.
# shellcheck disable=SC2086
cargo build --release $darwin_flags
# shellcheck disable=SC2086
env -u SDKROOT cargo zigbuild --release $zig_flags

rm -rf "$OUTDIR"
mkdir -p "$OUTDIR"
for target in $DARWIN_TARGETS $ZIG_TARGETS; do
  case "$target" in
    *-windows-*) cp "$BUILDDIR/$target/release/kagami.exe" "$OUTDIR/kagami-$target.exe" ;;
    *) cp "$BUILDDIR/$target/release/kagami" "$OUTDIR/kagami-$target" ;;
  esac
done

cd "$OUTDIR"
shasum -a 256 kagami-* > SHA256SUMS
cat SHA256SUMS
